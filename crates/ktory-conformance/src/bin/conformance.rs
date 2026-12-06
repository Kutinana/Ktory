fn main() -> std::process::ExitCode {
    match ktory_conformance::run(&ktory_conformance::repository_root()) {
        Ok(report) => {
            report.print(true);
            if report.success() {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
