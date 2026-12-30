use super::record::Record;
use crate::agent::task::Mode;
use std::collections::BTreeMap;

const MAX_FAILURES: usize = 5;

/// Turns results into a table with one line for each task, mode and model.
pub fn to_table(records: &[Record]) -> String {
    if records.is_empty() {
        return "No benchmark results yet.".to_string();
    }

    // A BTreeMap keeps its keys sorted, so the same task's lines end up next to each other.
    let mut groups: BTreeMap<_, Vec<&Record>> = BTreeMap::new();
    for record in records {
        let key = (&*record.task, mode_name(record.mode), &*record.model);
        groups.entry(key).or_default().push(record);
    }

    let mut table = format!(
        "{:<14} {:<10} {:>7} {:>8} {:>8} {:>6} {:>8}  {}\n",
        "Task", "Mode", "Passed", "Time", "AI time", "Steps", "Tokens", "Model"
    );
    for ((task, mode, model), runs) in groups {
        let passed = runs.iter().filter(|run| run.passed).count();
        let middle = |number: fn(&Record) -> f64| median(runs.iter().map(|run| number(run)).collect());

        table += &format!(
            "{task:<14} {mode:<10} {:>7} {:>7.1}s {:>7.1}s {:>6.0} {:>8.0}  {model}\n",
            format!("{passed}/{}", runs.len()),
            middle(|run| run.seconds),
            middle(|run| run.ai_seconds),
            middle(|run| f64::from(run.counts.steps)),
            middle(|run| run.tokens as f64),
        );
    }

    let passed = records.iter().filter(|run| run.passed).count();
    let wrong = records.iter().filter(|run| run.claimed && !run.passed).count();
    table += &format!("\n{passed} of {} runs passed.", records.len());
    let blind = records.iter().filter(|run| run.counts.blind > 0).count();
    if blind > 0 {
        table += &format!(" {blind} vision runs had steps without the picture, because of Groq's limits.");
    }
    if wrong > 0 {
        table += &format!(" In {wrong}, the AI said it was done but it wasn't.");
    }

    // The newest failures are the ones worth looking at.
    let failures: Vec<_> = records
        .iter()
        .rev()
        .filter_map(|run| Some(format!("\n  {}: {}", run.task, run.problem.as_ref()?)))
        .take(MAX_FAILURES)
        .collect();
    if !failures.is_empty() {
        table += &format!("\n\nLatest failures:{}\n", failures.concat());
    }

    table + "\nTime, steps and tokens are the middle value of each group's runs."
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Vision => "vision",
        Mode::TextOnly => "text-only",
    }
}

/// The middle value. Unlike an average, one very slow run doesn't spoil it.
fn median(mut numbers: Vec<f64>) -> f64 {
    if numbers.is_empty() {
        return 0.0;
    }
    numbers.sort_by(f64::total_cmp);

    let middle = numbers.len() / 2;
    if numbers.len() % 2 == 1 {
        numbers[middle]
    } else {
        (numbers[middle - 1] + numbers[middle]) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::record::example;

    #[test]
    fn finds_the_middle() {
        assert_eq!(median(vec![9.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(vec![4.0, 1.0, 2.0, 100.0]), 3.0);
        assert_eq!(median(vec![]), 0.0);
    }

    #[test]
    fn puts_each_task_and_mode_on_its_own_line() {
        let table = to_table(&[
            example("open-app", Mode::Vision, true, 4.0),
            example("open-app", Mode::TextOnly, true, 2.0),
            example("open-app", Mode::Vision, false, 8.0),
        ]);
        println!("{table}");

        let line = |mode| table.lines().find(|line| line.contains(mode)).unwrap();
        assert!(line("vision").contains("1/2") && line("vision").contains("6.0s"));
        assert!(line("text-only").contains("1/1"));
        assert!(table.contains("  open-app: TextEdit should be in front, but Safari is"));
        assert!(table.contains("2 of 3 runs passed. In 1, the AI said it was done but it wasn't."));
    }
}
