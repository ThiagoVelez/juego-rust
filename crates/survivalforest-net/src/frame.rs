//! Tramas: longitud u32 little endian (como máximo `MAX_FRAME`) y el mensaje en postcard.

use crate::MAX_FRAME;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{self, Read, Write};

fn bad(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    let body = postcard::to_stdvec(msg).map_err(bad)?;
    if body.len() > MAX_FRAME {
        return Err(bad("mensaje demasiado grande"));
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    w.write_all(&out)
}

/// Lee una trama. `InvalidData` si es demasiado grande o no se puede decodificar.
pub fn read_frame<R: Read, T: DeserializeOwned>(r: &mut R) -> io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(bad(format!("trama de {len} bytes")));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    postcard::from_bytes(&body).map_err(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Hello, ToHost};
    use std::io::Cursor;

    #[test]
    fn frame_roundtrip() {
        let m = ToHost::Hello(Hello {
            protocol: 1,
            game_version: "0.4.0".into(),
            name: "Ana".into(),
            mods: vec!["ejemplo@1.0".into()],
        });
        let mut buf = Vec::new();
        write_frame(&mut buf, &m).unwrap();
        write_frame(&mut buf, &ToHost::Ping).unwrap();
        let mut c = Cursor::new(buf);
        assert_eq!(read_frame::<_, ToHost>(&mut c).unwrap(), m);
        assert_eq!(read_frame::<_, ToHost>(&mut c).unwrap(), ToHost::Ping);
    }

    #[test]
    fn oversized_frame_rejected() {
        let mut buf = (5u32 << 20).to_le_bytes().to_vec();
        buf.extend([0u8; 16]);
        let e = read_frame::<_, ToHost>(&mut Cursor::new(buf)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn garbage_frame_rejected() {
        let mut buf = 3u32.to_le_bytes().to_vec();
        buf.extend([250u8, 251, 252]);
        let e = read_frame::<_, ToHost>(&mut Cursor::new(buf)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn truncated_frame_is_eof() {
        let mut buf = 10u32.to_le_bytes().to_vec();
        buf.extend([0u8; 3]);
        let e = read_frame::<_, ToHost>(&mut Cursor::new(buf)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
    }
}
