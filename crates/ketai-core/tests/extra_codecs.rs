//! Decoders extra registrados por quien usa ketai-core (por ejemplo, uno
//! del sistema operativo). En su propio binario de test: el registro de
//! codecs se arma una sola vez por proceso.

use std::sync::atomic::{AtomicBool, Ordering};

use ketai_core::decoder::{codecs, set_extra_codecs};
use symphonia::core::codecs::CodecRegistry;

static CALLED: AtomicBool = AtomicBool::new(false);

fn extra(_: &mut CodecRegistry) {
  CALLED.store(true, Ordering::SeqCst);
}

#[test]
fn extra_codecs_are_registered_once_and_only_before_first_use() {
  assert!(set_extra_codecs(extra), "before the registry exists it is accepted");
  codecs();
  assert!(CALLED.load(Ordering::SeqCst), "the extra registration ran");
  assert!(!set_extra_codecs(extra), "too late once the registry exists");
}
