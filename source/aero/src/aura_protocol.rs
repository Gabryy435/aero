//! Pipe protocol shared between the desktop process and the isolated Aura SDK.
use serde::{Deserialize, Serialize};

pub const WORKER_FLAG: &str = "--aura-worker";
pub const DISCOVER: &str = "discover";
/// ASUS drivers may also write to stdout.
pub const MARK: &str = "\u{1e}aero:";
pub const RELEASED: i32 = 0;

#[derive(Serialize, Deserialize)]
pub struct Color {
    pub color: String,
    pub brightness: u8,
}

/// One frame for every device, in listing order: six hex digits per light.
/// An empty string leaves that device as it is.
#[derive(Serialize, Deserialize)]
pub struct Paint {
    pub paint: Vec<String>,
}

/// What the SDK says about one Aura device.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct AuraDevice {
    pub name: String,
    /// ASUS type code: 0x80000 keyboard, 0x70000 memory, 0x10000 motherboard...
    pub kind: u32,
    /// Lights are a flat list; matrix devices store them row by row.
    pub width: u32,
    pub height: u32,
    pub lights: usize,
    /// Keyboards only: key code, column and row of every key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<(u16, i32, i32)>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Reply {
    #[serde(default)]
    pub ready: bool,
    pub leds: Option<usize>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices: Option<Vec<AuraDevice>>,
}
