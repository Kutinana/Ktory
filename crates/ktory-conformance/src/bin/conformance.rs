fn main() -> std::process::ExitCode {
    let root = ktory_conformance::repository_root();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag, path] = args.as_slice()
        && flag == "--record"
    {
        return match ktory_conformance::record_case(&root, path) {
            Ok(json) => {
                println!("{json}");
                std::process::ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    if !args.is_empty() {
        eprintln!("Usage: conformance [--record <case.json>]");
        return std::process::ExitCode::FAILURE;
    }
    match ktory_conformance::run(&root) {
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
