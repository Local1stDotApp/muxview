use muxview_web::config::WebConfig;

fn main() {
    if let Err(error) = WebConfig::from_environment() {
        eprintln!("muxview-web: {error}");
        std::process::exit(2);
    }
}
