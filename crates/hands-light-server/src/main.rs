use hands_light_server::{run_stdio, Server};

fn main() {
    let server = match Server::from_environment() {
        Ok(server) => server,
        Err(error) => {
            eprintln!("hands-light startup failed: {error}");
            std::process::exit(1);
        }
    };
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("self-test") => server
            .with_deterministic_test_mode()
            .self_test()
            .map(|value| println!("{value}")),
        Some(other) => Err(format!("unknown mode '{other}'")),
        None => run_stdio(server),
    };
    if let Err(error) = result {
        eprintln!("hands-light failed: {error}");
        std::process::exit(1);
    }
}
