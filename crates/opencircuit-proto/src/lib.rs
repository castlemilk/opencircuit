pub mod opencircuit {
    pub mod v1 {
        include!(concat!(env!("OUT_DIR"), "/opencircuit.v1.rs"));
    }
}

pub use opencircuit::v1::*;
