use std::process::ExitCode;

fn main() -> ExitCode {
    match earbeat::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
