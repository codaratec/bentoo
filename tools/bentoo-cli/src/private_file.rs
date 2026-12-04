// SPDX-License-Identifier: MIT
//! Create one new secret file without adopting or replacing existing objects.
//! Windows pins the exact file against writes/renames and rolls it back through
//! that handle. Linux uses a held parent and checks identity before unlinkat;
//! it does not promise isolation from hostile same-UID directory renames.
use crate::native_file_ops::{self, HeldDirectory};
use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};

const MAX_SECRET: usize = 64 * 1024;

/// Recheck an existing secret's exact mode/DACL before a caller reads it.
/// This reads metadata only; callers still bind their own contents and identity.
pub(crate) fn verify_private_path(path: &Path) -> io::Result<()> {
    let path = native_file_ops::normalized_file_path(path)?;
    let (held, _) = native_file_ops::file_identity(&path)?;
    if native_file_ops::file_link_count(&path)? != 1 {
        return Err(io::Error::other("private file has an unexpected hard link"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // READ_CONTROL | FILE_READ_ATTRIBUTES: no secret content access.
        options
            .access_mode(0x0002_0080)
            .share_mode(1 | 2)
            .custom_flags(0x0020_0000);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000 | 0x0002_0000); // O_PATH | O_NOFOLLOW
    }
    let file = options.open(&path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_SECRET as u64 {
        return Err(io::Error::other(
            "private file is not a bounded regular object",
        ));
    }
    held.check()?;
    platform::verify(&file)?;
    held.check()?;
    if native_file_ops::file_link_count(&path)? != 1 {
        return Err(io::Error::other("private file link count changed"));
    }
    Ok(())
}

pub(crate) struct NewPrivateFile {
    directory: HeldDirectory,
    path: PathBuf,
    file: File,
    written: usize,
}
impl NewPrivateFile {
    pub(crate) fn create(path: &Path) -> io::Result<Self> {
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        let path = native_file_ops::normalized_file_path(&path)?;
        let directory = native_file_ops::hold_directory(path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "secret file has no parent")
        })?)?;
        directory.check()?;
        let file = platform::create(&directory, &path)?;
        let this = Self {
            directory,
            path,
            file,
            written: 0,
        };
        if let Err(error) = this
            .directory
            .check()
            .and_then(|_| platform::verify(&this.file))
        {
            // No secret bytes have been written. Never unlink an arbitrary path.
            let _ = this.rollback();
            return Err(error);
        }
        Ok(this)
    }
    pub(crate) fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let length = self
            .written
            .checked_add(bytes.len())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "secret file byte bound"))?;
        if length > MAX_SECRET {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "secret file exceeds 64 KiB",
            ));
        }
        self.directory.check()?;
        platform::verify(&self.file)?;
        self.file.write_all(bytes)?;
        self.written = length;
        Ok(())
    }
    /// Sync and verify while preserving ownership for an explicit rollback.
    pub(crate) fn finish(&self) -> io::Result<()> {
        self.file.sync_all()?;
        self.directory.check()?;
        platform::verify(&self.file)
    }
    /// Finish one file and release its handle. Multi-file callers should finish
    /// all owners successfully before dropping any of them.
    #[cfg(test)]
    pub(crate) fn commit(self) -> io::Result<()> {
        self.finish()
    }
    /// Explicit cleanup, never an implicit Drop that could conceal IO errors.
    pub(crate) fn rollback(self) -> io::Result<()> {
        self.directory.check()?;
        platform::rollback(&self.directory, &self.path, &self.file)
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        ffi::c_void,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr,
    };
    type Handle = *mut c_void;
    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: *mut c_void,
        inherit: i32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
        fn CreateFileW(
            path: *const u16,
            access: u32,
            share: u32,
            security: *const SecurityAttributes,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn SetFileInformationByHandle(
            file: Handle,
            class: i32,
            info: *const c_void,
            size: u32,
        ) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(
            token: Handle,
            class: i32,
            buffer: *mut c_void,
            size: u32,
            needed: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *const c_void, text: *mut *mut u16) -> i32;
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorControl(
            descriptor: *const c_void,
            control: *mut u16,
            revision: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorDacl(
            descriptor: *const c_void,
            present: *mut i32,
            dacl: *mut *mut c_void,
            defaulted: *mut i32,
        ) -> i32;
        fn GetAclInformation(acl: *const c_void, info: *mut c_void, length: u32, class: i32)
            -> i32;
        fn GetAce(acl: *const c_void, index: u32, ace: *mut *mut c_void) -> i32;
        fn IsValidAcl(acl: *const c_void) -> i32;
        fn IsValidSid(sid: *const c_void) -> i32;
        fn GetLengthSid(sid: *const c_void) -> u32;
        fn GetSecurityInfo(
            file: Handle,
            kind: i32,
            info: u32,
            owner: *mut *mut c_void,
            group: *mut *mut c_void,
            dacl: *mut *mut c_void,
            sacl: *mut *mut c_void,
            descriptor: *mut *mut c_void,
        ) -> u32;
    }
    struct Local(*mut c_void);
    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: owned LocalAlloc allocation returned by a conversion API.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
    fn local_text(value: &Local) -> io::Result<String> {
        let ptr = value.0.cast::<u16>();
        if ptr.is_null() {
            return Err(io::Error::other("null security descriptor text"));
        }
        let mut len = 0;
        // SAFETY: Win32 conversion APIs return terminated UTF-16 LocalAlloc
        // strings. The bound prevents an unbounded scan if that contract fails.
        unsafe {
            while len < 8192 && *ptr.add(len) != 0 {
                len += 1;
            }
            if len == 8192 {
                return Err(io::Error::other("oversized security descriptor"));
            }
            String::from_utf16(std::slice::from_raw_parts(ptr, len)).map_err(io::Error::other)
        }
    }
    fn expected_sid() -> io::Result<String> {
        let mut token = ptr::null_mut();
        // SAFETY: current-process pseudo-handle, valid output pointer.
        if unsafe { OpenProcessToken(GetCurrentProcess(), 0x0008, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful API returned one owned token handle.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut needed = 0;
        // SAFETY: first call requests the size only; TokenUser is class 1.
        unsafe {
            GetTokenInformation(token.as_raw_handle(), 1, ptr::null_mut(), 0, &mut needed);
        }
        if !(std::mem::size_of::<usize>() as u32..=65536).contains(&needed) {
            return Err(io::Error::other("invalid process token user size"));
        }
        // usize alignment supports the TOKEN_USER structure's first SID pointer.
        let mut storage = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
        // SAFETY: aligned buffer has at least `needed` bytes and stays live.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                1,
                storage.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful TokenUser response starts with SID_AND_ATTRIBUTES.
        let sid = unsafe { *storage.as_ptr().cast::<*const c_void>() };
        let mut text = ptr::null_mut();
        // SAFETY: SID points into the live TokenUser buffer; output is owned.
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        local_text(&Local(text.cast()))
    }
    pub(super) fn create(directory: &HeldDirectory, path: &Path) -> io::Result<File> {
        directory.check()?;
        let dacl = wide(&format!("D:P(A;;FA;;;{})", expected_sid()?));
        let mut descriptor = ptr::null_mut();
        // SAFETY: terminated SDDL, SDDL_REVISION_1, valid output pointer.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                dacl.as_ptr(),
                1,
                &mut descriptor,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let descriptor = Local(descriptor);
        let security = SecurityAttributes {
            length: std::mem::size_of::<SecurityAttributes>() as u32,
            descriptor: descriptor.0,
            inherit: 0,
        };
        let path = wide(
            path.to_str()
                .ok_or_else(|| io::Error::other("non-UTF8 secret path"))?,
        );
        // CREATE_NEW, no sharing, OPEN_REPARSE_POINT. Held ancestors deny
        // replacement. The protected user-only DACL exists BEFORE any bytes.
        // https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew
        // SAFETY: all arguments stay live; success transfers one owned handle.
        let raw = unsafe {
            CreateFileW(
                path.as_ptr(),
                0x80000000 | 0x40000000 | 0x00010000,
                0,
                &security,
                1,
                0x80 | 0x00200000,
                ptr::null_mut(),
            )
        };
        if raw as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a successful CreateFileW returned this owned file handle.
        Ok(unsafe { File::from_raw_handle(raw) })
    }
    pub(super) fn verify(file: &File) -> io::Result<()> {
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("secret target is not a regular file"));
        }
        let mut descriptor = ptr::null_mut();
        // SAFETY: live readable file handle, SE_FILE_OBJECT, query DACL only.
        let error = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                1,
                4,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            )
        };
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        let descriptor = Local(descriptor);
        verify_descriptor(&descriptor)
    }
    fn verify_descriptor(descriptor: &Local) -> io::Result<()> {
        if descriptor.0.is_null() {
            return Err(io::Error::other("missing secret file descriptor"));
        }
        let (mut control, mut revision, mut present, mut defaulted) = (0u16, 0u32, 0i32, 0i32);
        let mut dacl = ptr::null_mut();
        // Check the actual protected DACL and ACE, rather than SDDL rendering:
        // Windows may canonicalize SID aliases and auto-inheritance flags.
        // SAFETY: live system-returned descriptor; all outputs are valid.
        if unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) } == 0
            || unsafe {
                GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut dacl, &mut defaulted)
            } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if control & 0x1004 != 0x1004 || present == 0 || dacl.is_null() || defaulted != 0 {
            return Err(io::Error::other(
                "secret file DACL is not explicitly protected",
            ));
        }
        // SAFETY: non-null ACL supplied by the security descriptor API.
        if unsafe { IsValidAcl(dacl) } == 0 {
            return Err(io::Error::other("invalid secret file ACL"));
        }
        #[repr(C)]
        struct AclSize {
            count: u32,
            used: u32,
            free: u32,
        }
        let mut size = AclSize {
            count: 0,
            used: 0,
            free: 0,
        };
        // SAFETY: live DACL, AclSizeInformation=2 and exact output structure.
        if unsafe {
            GetAclInformation(
                dacl,
                (&mut size as *mut AclSize).cast(),
                std::mem::size_of::<AclSize>() as u32,
                2,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if size.count != 1 {
            return Err(io::Error::other(
                "secret file requires exactly one access rule",
            ));
        }
        let mut ace = ptr::null_mut();
        // SAFETY: DACL reports exactly one ACE; GetAce bounds index zero.
        if unsafe { GetAce(dacl, 0, &mut ace) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if ace.is_null() {
            return Err(io::Error::other("missing secret access rule"));
        }
        let bytes = ace.cast::<u8>();
        // SAFETY: GetAce returned a live ACE_HEADER (four bytes).
        let (kind, flags, length) = unsafe {
            (
                *bytes,
                *bytes.add(1),
                ptr::read_unaligned(bytes.add(2).cast::<u16>()),
            )
        };
        if kind != 0 || flags != 0 || length < 16 {
            return Err(io::Error::other("invalid secret access rule type/flags"));
        }
        // SAFETY: ACCESS_ALLOWED_ACE has mask at offset four and SID at eight;
        // length above admits the SID header before validating its full size.
        let (mask, sid) = unsafe {
            (
                ptr::read_unaligned(bytes.add(4).cast::<u32>()),
                bytes.add(8).cast::<c_void>(),
            )
        };
        // SAFETY: live SID header within the returned ACE. IsValidSid verifies
        // its shape; GetLengthSid is called only after that succeeds.
        if mask != 0x001f01ff
            || unsafe { IsValidSid(sid) } == 0
            || unsafe { GetLengthSid(sid) } != u32::from(length) - 8
        {
            return Err(io::Error::other("invalid secret file full-access SID rule"));
        }
        let mut text = ptr::null_mut();
        // SAFETY: validated SID within the live descriptor, owned output text.
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if local_text(&Local(text.cast()))? != expected_sid()? {
            return Err(io::Error::other(
                "secret file protected DACL verification failed",
            ));
        }
        Ok(())
    }
    pub(super) fn rollback(
        _directory: &HeldDirectory,
        _path: &Path,
        file: &File,
    ) -> io::Result<()> {
        let delete: u8 = 1; // FILE_DISPOSITION_INFO.DeleteFile is a BOOLEAN.
                            // SAFETY: DELETE-access handle to our CREATE_NEW object; the operation
                            // targets that handle, never a name that could have been substituted.
                            // https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-setfileinformationbyhandle
        if unsafe {
            SetFileInformationByHandle(file.as_raw_handle(), 4, (&delete as *const u8).cast(), 1)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn competing_write(path: &Path) -> bool {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .share_mode(7)
            .open(path)
            .is_ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn check(sddl: &str) -> io::Result<()> {
            let input = wide(sddl);
            let mut descriptor = ptr::null_mut();
            // SAFETY: bounded terminated SDDL fixture, revision 1, owned output.
            if unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    input.as_ptr(),
                    1,
                    &mut descriptor,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            verify_descriptor(&Local(descriptor))
        }
        #[test]
        fn binary_acl_accepts_equivalent_renderings_and_rejects_extra_access() {
            let sid = expected_sid().unwrap();
            for flags in ["P", "PAI"] {
                assert!(check(&format!("D:{flags}(A;;FA;;;{sid})")).is_ok());
            }
            for sddl in [
                format!("D:(A;;FA;;;{sid})"),
                "D:P".into(),
                format!("D:P(A;;FA;;;{sid})(A;;FR;;;WD)"),
                "D:P(A;;FA;;;WD)".into(),
                format!("D:P(A;;FR;;;{sid})"),
                format!("D:P(D;;FA;;;{sid})"),
                format!("D:P(A;ID;FA;;;{sid})"),
                format!("D:P(A;OI;FA;;;{sid})"),
            ] {
                assert!(check(&sddl).is_err(), "unsafe fixture ACL accepted");
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::{
        ffi::{c_char, c_int, c_uint, CString},
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::{
                ffi::OsStrExt,
                fs::{MetadataExt, PermissionsExt},
            },
        },
    };
    unsafe extern "C" {
        fn openat(fd: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
        fn unlinkat(fd: c_int, name: *const c_char, flags: c_int) -> c_int;
        fn fchmod(fd: c_int, mode: c_uint) -> c_int;
    }
    fn leaf(path: &Path) -> io::Result<CString> {
        CString::new(
            path.file_name()
                .ok_or_else(|| io::Error::other("no secret filename"))?
                .as_bytes(),
        )
        .map_err(io::Error::other)
    }
    pub(super) fn create(directory: &HeldDirectory, path: &Path) -> io::Result<File> {
        let name = leaf(path)?;
        // SAFETY: live held parent, one validated relative leaf. O_RDWR|CREAT|
        // EXCL|NOFOLLOW|CLOEXEC|NONBLOCK; no existing object is opened.
        let fd = unsafe {
            openat(
                directory.handle().as_raw_fd(),
                name.as_ptr(),
                2 | 0o100 | 0o200 | 0o400000 | 0o2000000 | 0o4000,
                0o600u32,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful openat transferred one owned descriptor.
        let file = unsafe { File::from_raw_fd(fd) };
        // SAFETY: exact owned newly-created file; remove umask variation.
        if unsafe { fchmod(file.as_raw_fd(), 0o600) } != 0 {
            let error = io::Error::last_os_error();
            let _ = rollback(directory, path, &file);
            return Err(error);
        }
        Ok(file)
    }
    pub(super) fn verify(file: &File) -> io::Result<()> {
        let meta = file.metadata()?;
        if !meta.is_file() || meta.permissions().mode() & 0o777 != 0o600 || meta.nlink() != 1 {
            return Err(io::Error::other(
                "secret file mode/type/link verification failed",
            ));
        }
        Ok(())
    }
    pub(super) fn rollback(directory: &HeldDirectory, path: &Path, file: &File) -> io::Result<()> {
        let name = leaf(path)?;
        // SAFETY: direct relative metadata open, no following a final symlink.
        let fd = unsafe {
            openat(
                directory.handle().as_raw_fd(),
                name.as_ptr(),
                0o10000000 | 0o400000 | 0o2000000,
            )
        }; // O_PATH|NOFOLLOW|CLOEXEC
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: one owned metadata descriptor.
        let now = unsafe { File::from_raw_fd(fd) };
        let (old, current) = (file.metadata()?, now.metadata()?);
        if (old.dev(), old.ino()) != (current.dev(), current.ino()) || !current.is_file() {
            return Err(io::Error::other(
                "secret rollback identity changed; retained for review",
            ));
        }
        // Identity checked in the same held directory. This is NOT a promise
        // against a hostile same-UID actor renaming the leaf before unlinkat.
        // SAFETY: validated single leaf relative to the live held parent.
        if unsafe { unlinkat(directory.handle().as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::*;
    fn unsupported() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "private secret creation is reviewed on Windows and Linux",
        )
    }
    pub(super) fn create(_directory: &HeldDirectory, _path: &Path) -> io::Result<File> {
        Err(unsupported())
    }
    pub(super) fn verify(_file: &File) -> io::Result<()> {
        Err(unsupported())
    }
    pub(super) fn rollback(
        _directory: &HeldDirectory,
        _path: &Path,
        _file: &File,
    ) -> io::Result<()> {
        Err(unsupported())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_new_file_never_adopts_existing_and_rolls_back_its_object() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let path = stage.path.join("private-key.jwk");
        let mut file = NewPrivateFile::create(&path).unwrap();
        file.write_all(b"test secret").unwrap();
        assert!(NewPrivateFile::create(&path).is_err());
        #[cfg(windows)]
        {
            assert!(!platform::competing_write(&path));
            assert!(std::fs::remove_file(&path).is_err());
        }
        file.rollback().unwrap();
        assert!(!path.exists());
        let mut file = NewPrivateFile::create(&path).unwrap();
        file.write_all(b"committed fixture").unwrap();
        file.commit().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"committed fixture");
        assert!(NewPrivateFile::create(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"committed fixture");
    }
    #[test]
    fn oversized_secret_is_rejected_before_writing() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let path = stage.path.join("private-key.jwk");
        let mut file = NewPrivateFile::create(&path).unwrap();
        assert!(file.write_all(&vec![0; MAX_SECRET + 1]).is_err());
        assert_eq!(file.file.metadata().unwrap().len(), 0);
        file.rollback().unwrap();
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn replaced_linux_rollback_leaf_is_retained() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let path = stage.path.join("private-key.jwk");
        let file = NewPrivateFile::create(&path).unwrap();
        std::fs::rename(&path, stage.path.join("retained-original")).unwrap();
        std::fs::write(&path, b"replacement sentinel").unwrap();
        assert!(file.rollback().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement sentinel");
    }
}
