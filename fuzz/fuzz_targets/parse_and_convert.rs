//! Arbitrary bytes, read as lossy UTF-8, through every converter.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    mathconv_fuzz::check(&String::from_utf8_lossy(data));
});
