// Compression module - SDT and Gorilla encoding

pub mod sdt;
pub mod gorilla;

pub use sdt::{compress_sdt, decompress_sdt};
pub use gorilla::{encode_timestamp, decode_timestamp, encode_value, decode_value};