//! White-box tests for pipeline creation, GPU faults and the Sculpt tool pass.

use super::{
    drain_gpu_error, record_gpu_error, record_gpu_fault, GpuErrorLatch,
    SculptSurfaceFeedbackBindings,
};

mod faults;
mod live_pass;
mod peers;
mod readback;
mod sculpt;
