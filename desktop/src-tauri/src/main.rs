mod agent;
mod api_key;
mod setup;

use std::env;

fn main() {
    dotenvy::dotenv().ok();

    if env::args().nth(1).as_deref() == Some(agent::WORKER_FLAG) {
        run_as_agent();
        return;
    }

    tauri::Builder::default()
        .manage(agent::Agent::default())
        .invoke_handler(tauri::generate_handler![
            agent::start,
            agent::stop,
            api_key::save_key,
            setup::setup,
            setup::open_settings
        ])
        .run(tauri::generate_context!())
        .expect("could not start the window");
}

#[tokio::main]
async fn run_as_agent() {
    rustdive::worker::run::run_worker().await;
}
