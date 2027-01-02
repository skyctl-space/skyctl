use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("camera: {0}")]
    Camera(String),
    #[error("mount: {0}")]
    Mount(String),
    #[error("focuser: {0}")]
    Focuser(String),
    #[error("rotator: {0}")]
    Rotator(String),
    #[error("flat cover: {0}")]
    Cover(String),
    #[error("power output: {0}")]
    Power(String),
    /// The kernel refused the write (EACCES/EPERM): the service user may not touch the port's files. Kept apart so the person is told what to do.
    #[error("power output: {0}")]
    PowerDenied(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("invalid argument: {0}")]
    Invalid(String),
    #[error("timeout waiting for frame")]
    Timeout,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
