fn main() -> std::process::ExitCode {
    rdpmulti::console::attach_or_null();
    rdpmulti::run()
}
