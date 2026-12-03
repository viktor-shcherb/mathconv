//! MathML generated from a grammar, through every converter.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    mathconv_fuzz::check(&mathconv_fuzz::grammar::mathml(data));
});
