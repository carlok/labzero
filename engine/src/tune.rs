//! Search constants that can be changed at run time through UCI options, so
//! that match runs can switch a feature off or tune it without a rebuild.

use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

pub struct Param {
    pub name: &'static str,
    value: AtomicI32,
    pub default: i32,
    pub min: i32,
    pub max: i32,
}

impl Param {
    const fn new(name: &'static str, default: i32, min: i32, max: i32) -> Self {
        Self {
            name,
            value: AtomicI32::new(default),
            default,
            min,
            max,
        }
    }

    #[inline(always)]
    pub fn get(&self) -> i32 {
        self.value.load(Relaxed)
    }
}

macro_rules! params {
    ($($name:ident = $default:expr, $min:expr, $max:expr;)*) => {
        $(#[allow(non_upper_case_globals)]
        pub static $name: Param = Param::new(stringify!($name), $default, $min, $max);)*
        pub static ALL: &[&Param] = &[$(&$name),*];
    };
}

params! {
    RfpDepth = 8, 0, 16;
    RfpMargin = 64, 20, 200;
    RazorMargin = 281, 100, 9999;
    NmpDepth = 3, 1, 99;
    NmpBase = 4, 1, 6;
    NmpDiv = 169, 50, 500;
    LmrBase = 86, 0, 200;
    LmrDiv = 179, 120, 400;
    LmrHist = 8136, 2000, 30000;
    LmpBase = 2, 1, 99;
    FutBase = 100, 20, 400;
    FutMargin = 79, 20, 300;
    HistPrune = 3492, 500, 99999;
    SeeQuiet = 13, 5, 9999;
    SeeNoisy = 49, 20, 9999;
    SingularDepth = 7, 4, 99;
    SingularMargin = 2, 1, 8;
    ProbDepth = 5, 3, 99;
    ProbMargin = 194, 80, 500;
    IirDepth = 4, 2, 99;
    AspDelta = 23, 5, 100;
    CorrPawn = 33, 0, 300;
    CorrCont = 47, 0, 300;
    QsMargin = 203, 50, 600;
    CorrSide = 60, 0, 300;
    NmpOffset = 100, -100, 400;
    DoubleMargin = 24, 0, 200;
    LmrCut = 1536, 0, 4096;
    LmrPv = 1024, 0, 4096;
    LmrFlat = 512, 0, 3072;
    LmrHashNoisy = 768, 0, 3072;
    LmrCheck = 768, 0, 3072;
    HistBonus = 150, 20, 500;
    ContTwo = 128, 0, 384;
    ContFour = 64, 0, 384;
    ClockMoves = 24, 6, 60;
    ClockInc = 75, 0, 100;
    ClockHard = 4, 1, 12;
}

/// Set by name; false when unknown or out of range.
pub fn set(name: &str, value: i32) -> bool {
    match ALL.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) if (p.min..=p.max).contains(&value) => {
            p.value.store(value, Relaxed);
            true
        }
        _ => false,
    }
}
