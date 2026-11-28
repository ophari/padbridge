use padbridge_ffi::Color;

// Window & shell dimensions
pub const WINDOW_W: i32 = 1080;
pub const WINDOW_H: i32 = 720;
pub const HEADER_H: i32 = 64;
pub const FOOTER_H: i32 = 40;
pub const PAD_X: i32 = 28;
pub const CONTENT_TOP: i32 = HEADER_H + 22;

// Radii
pub const RADIUS_CARD: i32 = 14;
pub const RADIUS_SUBCARD: i32 = 10;
pub const RADIUS_BTN: i32 = 10;
pub const RADIUS_BADGE: i32 = 8;

// Stitch Dark Mode Palette (exact RGB values from stitch_clean_desktop_app_redesign)
pub const BG: Color = Color::new(16, 19, 26); // #10131A
pub const SURFACE_LOWEST: Color = Color::new(11, 14, 21); // #0B0E15
pub const SURFACE_LOW: Color = Color::new(25, 27, 35); // #191B23
pub const SURFACE_CONTAINER: Color = Color::new(29, 32, 39); // #1D2027
pub const SURFACE_HIGH: Color = Color::new(39, 42, 49); // #272A31
pub const SURFACE_HIGH_HOVER: Color = Color::new(50, 54, 64);
pub const SURFACE_HIGHEST: Color = Color::new(50, 53, 60); // #32353C

pub const OUTLINE_VARIANT: Color = Color::new(66, 71, 84); // #424754
pub const OUTLINE_SUBTLE: Color = Color::new(45, 50, 62);
pub const OUTLINE: Color = Color::new(140, 144, 159); // #8C909F

pub const ON_SURFACE: Color = Color::new(225, 226, 236); // #E1E2EC
pub const ON_SURFACE_VARIANT: Color = Color::new(194, 198, 214); // #C2C6D6
pub const ON_SURFACE_MUTED: Color = Color::new(138, 145, 162);

pub const PRIMARY: Color = Color::new(173, 198, 255); // #ADC6FF
pub const PRIMARY_HOVER: Color = Color::new(196, 214, 255);
pub const ON_PRIMARY: Color = Color::new(0, 46, 106); // #002E6A
pub const PRIMARY_CONTAINER: Color = Color::new(28, 42, 74);

pub const SUCCESS: Color = Color::new(22, 163, 74); // #16A34A
pub const SUCCESS_CONTAINER: Color = Color::new(20, 51, 34); // #143322
pub const ON_SUCCESS_CONTAINER: Color = Color::new(134, 239, 172); // #86EFAC

pub const WARNING: Color = Color::new(217, 119, 6); // #D97706
pub const WARNING_CONTAINER: Color = Color::new(43, 32, 16); // #2B2010
pub const ON_WARNING_CONTAINER: Color = Color::new(252, 211, 77); // #FCD34D

pub const ERROR: Color = Color::new(255, 180, 171); // #FFB4AB
pub const ERROR_CONTAINER: Color = Color::new(147, 0, 10); // #93000A
pub const ON_ERROR_CONTAINER: Color = Color::new(255, 218, 214); // #FFDAD6
pub const ERROR_BORDER: Color = Color::new(127, 29, 29);

pub const KNOB_WHITE: Color = Color::new(248, 250, 252);
