//! 파일의 원하는 위치에서 바로 읽기·쓰기 (여러 작업이 같은 파일을 동시에 읽어도 안전)

use std::fs::File;
use std::io;

#[cfg(unix)]
pub fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    f.read_at(buf, off)
}

#[cfg(windows)]
pub fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    use std::os::windows::fs::FileExt;
    f.seek_read(buf, off)
}

#[cfg(unix)]
pub fn pwrite(f: &File, buf: &[u8], off: u64) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    f.write_at(buf, off)
}

#[cfg(windows)]
pub fn pwrite(f: &File, buf: &[u8], off: u64) -> io::Result<usize> {
    use std::os::windows::fs::FileExt;
    f.seek_write(buf, off)
}

/// buf를 끝까지 채움 (파일이 짧으면 나머지는 0으로 둠)
pub fn pread_exact(f: &File, buf: &mut [u8], mut off: u64) -> io::Result<()> {
    let mut done = 0;
    while done < buf.len() {
        let n = pread(f, &mut buf[done..], off)?;
        if n == 0 {
            for b in &mut buf[done..] {
                *b = 0;
            }
            return Ok(());
        }
        done += n;
        off += n as u64;
    }
    Ok(())
}

pub fn pwrite_all(f: &File, mut buf: &[u8], mut off: u64) -> io::Result<()> {
    while !buf.is_empty() {
        let n = pwrite(f, buf, off)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "write_at returned 0"));
        }
        buf = &buf[n..];
        off += n as u64;
    }
    Ok(())
}
