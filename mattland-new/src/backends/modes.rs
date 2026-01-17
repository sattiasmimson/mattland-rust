use smithay::output::Mode;

pub const REFRESH_RATE_60HZ: i32 = 60_000;
#[allow(dead_code)]
pub const REFRESH_RATE_144HZ: i32 = 144_000;

#[allow(dead_code)]
pub fn mode_800x600() -> Mode {
    Mode {
        size: (800, 600).into(),
        refresh: REFRESH_RATE_60HZ,
    }
}

#[allow(dead_code)]
pub fn mode_1024x768() -> Mode {
    Mode {
        size: (1024, 768).into(),
        refresh: REFRESH_RATE_60HZ,
    }
}

#[allow(dead_code)]
pub fn mode_1280x720() -> Mode {
    Mode {
        size: (1280, 720).into(),
        refresh: REFRESH_RATE_60HZ,
    }
}

#[allow(dead_code)]
pub fn mode_1920x1080() -> Mode {
    Mode {
        size: (1920, 1080).into(),
        refresh: REFRESH_RATE_60HZ,
    }
}

pub fn create_mode(size: (i32, i32), refresh: i32) -> Mode {
    Mode {
        size: size.into(),
        refresh,
    }
}

