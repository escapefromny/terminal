use terminal::cli::{self, Action};

fn main() {
    match cli::parse(std::env::args().skip(1)) {
        Action::Print(text) => println!("{text}"),
        Action::Run => {
            env_logger::init();
            terminal::app::run();
        }
    }
}
