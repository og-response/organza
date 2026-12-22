//! Direct3D and DXGI: the device, its resources, and the swap chain of a window.

use std::ffi::c_void;

use super::com::{Guid, HResult, IUnknown, interface};

interface! {
    /// What every object of DXGI is.
    IDXGIObject, IDXGIObjectVtable: IUnknown, 0xaec22fb8_76f3_4639_9be0_28eb43a67a2e {
        fn SetPrivateData(name: *const Guid, size: u32, data: *const c_void) -> HResult;
        fn SetPrivateDataInterface(name: *const Guid, unknown: *const IUnknown) -> HResult;
        fn GetPrivateData(name: *const Guid, size: *mut u32, data: *mut c_void) -> HResult;
        fn GetParent(id: *const Guid, parent: *mut *mut c_void) -> HResult;
    }
}
