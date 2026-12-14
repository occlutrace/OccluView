//! White-box tests for renderer construction, peers, GPU faults and the Sculpt passes.

use super::{
    drain_gpu_error, record_gpu_error, record_gpu_fault, GpuErrorLatch,
    SculptSurfaceFeedbackBindings,
};

mod faults;
mod live_pass;
mod peers;
mod readback;
mod sculpt;
