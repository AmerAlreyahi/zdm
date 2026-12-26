//! Downloads one link: `cargo run -p zdm-core --example get -- <url> <folder>`.
use std::io::Write;
use std::time::Duration;
use zdm_core::{Engine, New, State};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(url), Some(folder)) = (args.next(), args.next()) else {
        return Err("Usage: get <url> <folder>".into());
    };
    let folder = std::path::absolute(folder)?;
    // Its own list, so it doesn't pick up or change the app's.
    let engine = Engine::open_with(&folder.join(".zdm-get"), zdm_core::Tuning::default())?;
    let new = New {
        url,
        name: String::new(),
        folder: folder.to_string_lossy().into_owned(),
        connections: 8,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Default::default(),
    };
    let id = engine.add(new).await?;
    let began = std::time::Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Some(d) = engine.list().into_iter().find(|d| d.id == id) else {
            break;
        };
        let size = d.size.map_or("?".into(), |s| (s >> 20).to_string());
        print!("\r{} of {size} MiB, {} KiB/s, {} parts   ", d.done >> 20, d.speed >> 10, d.parts.len());
        std::io::stdout().flush()?;
        match d.state {
            State::Done => {
                println!("\n{} in {:.1} s", d.path, began.elapsed().as_secs_f64());
                break;
            }
            State::NeedsYou => {
                engine.close().await;
                return Err(format!("\nStopped: {:?}", d.problem).into());
            }
            _ => {}
        }
    }
    engine.close().await;
    Ok(())
}
