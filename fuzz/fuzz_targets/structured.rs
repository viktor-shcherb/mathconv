//! MathML generated from a grammar, through every MathML converter and
//! LaTeX to LaTeX.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    mathconv_fuzz::check_markup(&mathconv_fuzz::grammar::mathml(data));
});
