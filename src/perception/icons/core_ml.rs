//! Safe wrappers around Apple's Core ML, so `unsafe` stays in this file.

use anyhow::{Context, Result, anyhow, bail};
use half::f16;
use objc2::{
    AnyThread,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_core_ml::{
    MLComputeUnits, MLDictionaryFeatureProvider, MLFeatureProvider, MLFeatureValue, MLModel,
    MLModelConfiguration, MLMultiArray, MLMultiArrayDataType,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSString, NSURL};
use std::{fs, path::Path, slice};

/// A block of numbers with a shape, such as [1, 3, 640, 640] for a colour picture.
pub struct Tensor(Retained<MLMultiArray>);

impl Tensor {
    pub fn new(shape: &[usize], values: &[f16]) -> Result<Self> {
        if shape.iter().product::<usize>() != values.len() {
            bail!("{} numbers don't fit the shape {shape:?}", values.len());
        }

        let numbers: Vec<_> = shape.iter().map(|size| NSNumber::new_usize(*size)).collect();
        // SAFETY: the shape and type are valid, and every number is filled in just below.
        let array = unsafe {
            MLMultiArray::initWithShape_dataType_error(
                MLMultiArray::alloc(),
                &NSArray::from_retained_slice(&numbers),
                MLMultiArrayDataType::Float16,
            )
        }
        .map_err(explain)?;

        let tensor = Self(array);
        if tensor.strides() != packed_strides(shape) {
            bail!("Core ML stored a tensor in an unexpected way");
        }
        // SAFETY: we just made this array with room for exactly this many f16 values, packed
        // together, and nothing else is using it yet.
        #[allow(deprecated)]
        unsafe {
            slice::from_raw_parts_mut(tensor.0.dataPointer().as_ptr().cast::<f16>(), values.len())
        }
        .copy_from_slice(values);

        Ok(tensor)
    }

    fn shape(&self) -> Vec<usize> {
        // SAFETY: only reads a property.
        unsafe { self.0.shape() }.iter().map(|size| size.as_usize()).collect()
    }

    fn strides(&self) -> Vec<usize> {
        // SAFETY: only reads a property.
        unsafe { self.0.strides() }.iter().map(|size| size.as_usize()).collect()
    }

    /// All the numbers, in order.
    pub fn to_vec(&self) -> Result<Vec<f32>> {
        let shape = self.shape();
        let row_length = *shape.last().context("The tensor is empty")?;
        let rows = shape.iter().product::<usize>() / row_length.max(1);

        let mut values = Vec::with_capacity(rows * row_length);
        for row in 0..rows {
            values.extend(self.row(row)?);
        }

        Ok(values)
    }

    /// One run of numbers along the last dimension, counting through all the others.
    pub fn row(&self, mut row: usize) -> Result<Vec<f32>> {
        let (shape, strides) = (self.shape(), self.strides());
        let (Some(length), Some(step)) = (shape.last(), strides.last()) else {
            bail!("The tensor is empty");
        };

        // The Neural Engine may leave gaps between rows, so work out where this one starts.
        let mut start = 0;
        for (size, stride) in shape.iter().zip(&strides).rev().skip(1) {
            start += row % size * stride;
            row /= size;
        }
        if row != 0 {
            bail!("The tensor has no such row");
        }

        // SAFETY: each position is inside the array, because every index is below its size and
        // `strides` are the array's own. The type is checked before reading.
        #[allow(deprecated)]
        let values = unsafe {
            let data = self.0.dataPointer().as_ptr();
            match self.0.dataType() {
                MLMultiArrayDataType::Float16 => (0..*length)
                    .map(|index| (*data.cast::<f16>().add(start + index * step)).to_f32())
                    .collect(),
                MLMultiArrayDataType::Float32 => (0..*length)
                    .map(|index| *data.cast::<f32>().add(start + index * step))
                    .collect(),
                other => bail!("Unsupported number type {other:?}"),
            }
        };

        Ok(values)
    }
}

/// Which part of the chip runs a model.
#[derive(Debug, Clone, Copy)]
pub enum Chip {
    /// Fast and efficient, but macOS can need many minutes to prepare a large model for it.
    NeuralEngine,
    Graphics,
}

pub struct Model(Retained<MLModel>);

impl Model {
    /// Loads a model package. The first time is slow, because macOS prepares it for this Mac;
    /// the result is kept next to the package.
    pub fn load(package: &Path, function: Option<&str>, chip: Chip) -> Result<Self> {
        let ready = package.with_extension("mlmodelc");
        if !ready.exists() {
            prepare(package, &ready)?;
        }

        let ready_url = url(&ready)?;
        // SAFETY: plain setters and a load from a folder that exists.
        unsafe {
            let settings = MLModelConfiguration::new();
            settings.setComputeUnits(match chip {
                Chip::NeuralEngine => MLComputeUnits::CPUAndNeuralEngine,
                Chip::Graphics => MLComputeUnits::CPUAndGPU,
            });
            if let Some(function) = function {
                settings.setFunctionName(Some(&NSString::from_str(function)));
            }

            MLModel::modelWithContentsOfURL_configuration_error(&ready_url, &settings)
        }
        .map(Self)
        .map_err(explain)
        .with_context(|| format!("Could not load {}", package.display()))
    }

    /// Runs a model that has a single output, and returns it.
    pub fn run(&self, inputs: &[(&str, &Tensor)]) -> Result<Tensor> {
        let names: Vec<_> = inputs.iter().map(|(name, _)| NSString::from_str(name)).collect();
        let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
        let values: Vec<Retained<AnyObject>> = inputs
            .iter()
            // SAFETY: wraps an array we own.
            .map(|(_, tensor)| unsafe { MLFeatureValue::featureValueWithMultiArray(&tensor.0) }.into())
            .collect();

        // SAFETY: every value is an MLFeatureValue, which is what the dictionary must hold.
        let inputs = unsafe {
            MLDictionaryFeatureProvider::initWithDictionary_error(
                MLDictionaryFeatureProvider::alloc(),
                &NSDictionary::from_retained_objects(&names, &values),
            )
        }
        .map_err(explain)?;

        // SAFETY: Core ML checks the names, shapes and types, and returns an error if they're wrong.
        let results = unsafe {
            self.0
                .predictionFromFeatures_error(ProtocolObject::from_ref(&*inputs))
        }
        .map_err(explain)?;

        // SAFETY: only reads from the results we just got.
        unsafe {
            let name = results.featureNames().anyObject();
            name.and_then(|name| results.featureValueForName(&name))
                .and_then(|value| value.multiArrayValue())
        }
        .map(Tensor)
        .context("The model gave no output")
    }
}

fn prepare(package: &Path, ready: &Path) -> Result<()> {
    if !package.exists() {
        bail!("{} is missing. Run scripts/download-models.sh first", package.display());
    }
    eprintln!("Preparing {} for this Mac, only needed once...", package.display());

    let package_url = url(package)?;
    // SAFETY: compiles a package that exists into a new temporary folder.
    #[allow(deprecated)]
    let temporary = unsafe { MLModel::compileModelAtURL_error(&package_url) }.map_err(explain)?;
    let temporary = temporary.path().context("Core ML gave no folder")?.to_string();

    // Copy under another name first, so stopping halfway can't leave a broken model behind.
    // The temporary folder may be on another disk, so it can't simply be moved.
    let partial = ready.with_extension(format!("partial-{}", std::process::id()));
    copy_folder(Path::new(&temporary), &partial)?;
    fs::remove_dir_all(&temporary).ok();

    if let Err(error) = fs::rename(&partial, ready) {
        fs::remove_dir_all(&partial).ok();
        // Another copy of this program may have finished first, which is just as good.
        if !ready.exists() {
            return Err(error.into());
        }
    }

    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;

    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }

    Ok(())
}

fn url(path: &Path) -> Result<Retained<NSURL>> {
    let path = path.to_str().context("The path has unusual characters")?;

    Ok(NSURL::fileURLWithPath(&NSString::from_str(path)))
}

fn packed_strides(shape: &[usize]) -> Vec<usize> {
    let mut strides = vec![1; shape.len()];
    for index in (1..shape.len()).rev() {
        strides[index - 1] = strides[index] * shape[index];
    }

    strides
}

fn explain(error: Retained<NSError>) -> anyhow::Error {
    anyhow!("Core ML: {}", error.localizedDescription())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_survive_the_trip() {
        let values: Vec<f16> = (0..24).map(|number| f16::from_f32(number as f32)).collect();
        let tensor = Tensor::new(&[2, 3, 4], &values).unwrap();

        assert_eq!(tensor.to_vec().unwrap(), (0..24).map(|n| n as f32).collect::<Vec<_>>());
        assert_eq!(tensor.row(4).unwrap(), vec![16.0, 17.0, 18.0, 19.0]);
        assert!(tensor.row(6).is_err());
    }

    #[test]
    fn the_shape_must_match() {
        assert!(Tensor::new(&[2, 2], &[f16::ONE; 3]).is_err());
    }

    #[test]
    fn a_missing_model_says_how_to_get_it() {
        let error = Model::load(Path::new("/nowhere/x.mlpackage"), None, Chip::Graphics).err().unwrap();

        assert!(error.to_string().contains("download-models.sh"));
    }
}
