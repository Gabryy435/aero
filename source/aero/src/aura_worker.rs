#![windows_subsystem = "windows"]
mod aura;
mod aura_protocol;

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == aura_protocol::WORKER_FLAG)
    {
        aura::serve()
    }
}
