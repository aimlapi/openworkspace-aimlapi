//! WebRTC's own decoder for H.264 is FFmpeg's, which is under the LGPL and linked into the library that is fetched.
//! Such code may not be part of a program here (decision 0019). FFmpeg is called by that decoder alone, by the
//! functions below. Because the program has its own of these names, the linker takes none of FFmpeg from the library.
//! In the library for Linux every name of its C libraries begins with `LK_`.
//!
//! They say that there is no decoder for H.264. The library asks once, hears it, and offers what is left: H.264 where
//! the system decodes it, as a Mac does, and VP8, VP9 and AV1 everywhere. The encoder is `without_openh264`.

use std::ffi::c_void;

/// The decoder fills in a description of what it wants before it asks whether there is such a decoder. The
/// description is about a kilobyte long, and nothing ever reads it.
type Description = [u64; 8192];

/// A function that the library finds by its name.
macro_rules! instead_of {
    ($($(#[$told:meta])* fn $name:ident($($given:ident: $of:ty),*) $(-> $answers:ty)? $does:block)*) => {$(
        $(#[$told])*
        #[cfg_attr(target_os = "linux", unsafe(export_name = concat!("LK_", stringify!($name))))]
        #[cfg_attr(not(target_os = "linux"), unsafe(no_mangle))]
        unsafe extern "C" fn $name($($given: $of),*) $(-> $answers)? $does
    )*};
}

instead_of! {
    fn avcodec_alloc_context3(_codec: *const c_void) -> *mut Description {
        Box::into_raw(Box::new([0; _]))
    }

    /// # Safety
    /// `kept` leads to what `avcodec_alloc_context3` gave, or to nothing.
    fn avcodec_free_context(kept: *mut *mut Description) {
        // SAFETY: by the above, and what is given back is forgotten where it was kept.
        unsafe {
            let given = kept.replace(std::ptr::null_mut());
            if !given.is_null() {
                drop(Box::from_raw(given));
            }
        }
    }

    fn avcodec_find_decoder(_format: i32) -> *const c_void {
        std::ptr::null()
    }
}

/// What is only called of a decoder that was found.
macro_rules! never_called {
    ($($name:ident)*) => {
        instead_of! {$(
            fn $name() -> *mut c_void {
                std::ptr::null_mut()
            }
        )*}
    };
}
never_called! {
    av_buffer_create av_buffer_get_opaque av_frame_alloc av_frame_free av_frame_unref av_image_check_size
    av_packet_alloc av_packet_free avcodec_align_dimensions avcodec_open2 avcodec_receive_frame avcodec_send_packet
}

#[cfg(test)]
mod tests {
    use crate::library::Library;

    #[test]
    fn nothing_of_ffmpeg_is_in_the_program() {
        // The library has to be in the program for this to say anything.
        drop(Library::new(false));
        let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let has = |name: &str| program.windows(name.len()).any(|at| at == name.as_bytes());
        assert!(has("PeerConnectionFactory"));
        // Its functions and its sources, which every part of it brings along. Its headers do not count: where a
        // program keeps what helps to debug it, WebRTC's own decoder names those that it was made with. The names are
        // written backwards, so that this test does not find itself.
        let own = [
            "zcollam_va",
            "peerf_va",
            "c.mem/lituvabil",
            "c.edoced/cedocvabil",
        ];
        let own = own.map(|name| name.chars().rev().collect::<String>());
        let found: Vec<_> = own.iter().filter(|name| has(name)).collect();
        assert!(found.is_empty(), "FFmpeg is in the program: {found:?}");
    }
}
