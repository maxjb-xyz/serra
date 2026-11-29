//! Minimal OpenRGB SDK TCP client.
//!
//! This implements protocol negotiation, controller enumeration, and direct
//! white static/off updates. Multi-mode effects are intentionally not guessed:
//! mode indices are controller-specific.

use crate::{Error, Lighting, LightingEffect, Result};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const DEFAULT_OPENRGB_ADDRESS: &str = "127.0.0.1:6742";
const MAGIC: &[u8; 4] = b"ORGB";
const HEADER_LEN: usize = 16;
const MAX_PACKET_SIZE: usize = 8 * 1024 * 1024;
const CLIENT_PROTOCOL_VERSION: u32 = 4;

const REQUEST_CONTROLLER_COUNT: u32 = 0;
const REQUEST_CONTROLLER_DATA: u32 = 1;
const REQUEST_PROTOCOL_VERSION: u32 = 40;
const SET_CLIENT_NAME: u32 = 50;
const UPDATE_LEDS: u32 = 1050;
const SET_CUSTOM_MODE: u32 = 1100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenRgbController {
    pub id: u32,
    pub name: String,
    pub vendor: String,
    pub device_type: u32,
}

pub struct OpenRgbClient {
    stream: TcpStream,
    protocol_version: u32,
}

impl OpenRgbClient {
    pub fn connect(address: impl ToSocketAddrs) -> Result<Self> {
        let stream = TcpStream::connect(address)?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut client = Self {
            stream,
            protocol_version: 0,
        };

        client.send_packet(
            0,
            REQUEST_PROTOCOL_VERSION,
            &CLIENT_PROTOCOL_VERSION.to_le_bytes(),
        )?;
        let (_, packet_id, payload) = client.read_packet()?;
        if packet_id != REQUEST_PROTOCOL_VERSION || payload.len() != 4 {
            return Err(Error::OpenRgbProtocol(
                "invalid protocol-version response".into(),
            ));
        }
        let server_version = u32::from_le_bytes(payload.try_into().expect("checked length"));
        client.protocol_version = server_version.min(CLIENT_PROTOCOL_VERSION);

        let mut name = b"Serra".to_vec();
        name.push(0);
        client.send_packet(0, SET_CLIENT_NAME, &name)?;
        Ok(client)
    }

    pub fn protocol_version(&self) -> u32 {
        self.protocol_version
    }

    pub fn enumerate_controllers(&mut self) -> Result<Vec<OpenRgbController>> {
        self.send_packet(0, REQUEST_CONTROLLER_COUNT, &[])?;
        let (_, packet_id, payload) = self.read_packet()?;
        if packet_id != REQUEST_CONTROLLER_COUNT || payload.len() < 4 {
            return Err(Error::OpenRgbProtocol(
                "invalid controller-count response".into(),
            ));
        }
        let count = read_u32(&payload, 0)?;
        let ids: Vec<u32> = if self.protocol_version >= 6 {
            (0..count)
                .map(|index| read_u32(&payload, 4 + index as usize * 4))
                .collect::<Result<_>>()?
        } else {
            (0..count).collect()
        };

        ids.into_iter().map(|id| self.read_controller(id)).collect()
    }

    /// Applies normalized white static lighting, or turns LEDs off.
    ///
    /// OpenRGB accepts one color for single-color controllers. Controllers with
    /// multiple independently addressable LEDs may reject this concise update;
    /// a later contract needs to expose zones/colors to address those precisely.
    pub fn set_lighting(&mut self, controller_id: u32, lighting: &Lighting) -> Result<()> {
        lighting.validate()?;
        match lighting.effect {
            LightingEffect::Static | LightingEffect::Off => {}
            LightingEffect::Breathing | LightingEffect::Wave => {
                return Err(Error::Unsupported(
                    "OpenRGB effect modes are controller-specific; use Static or Off".into(),
                ));
            }
        }

        self.send_packet(controller_id, SET_CUSTOM_MODE, &[])?;
        let intensity = if lighting.enabled && lighting.effect != LightingEffect::Off {
            (lighting.brightness * 255.0).round() as u8
        } else {
            0
        };
        // OpenRGB color data: total packet size, u16 color count, then 0x00BBGGRR.
        let mut payload = Vec::with_capacity(10);
        payload.extend_from_slice(&10_u32.to_le_bytes());
        payload.extend_from_slice(&1_u16.to_le_bytes());
        payload.extend_from_slice(
            &u32::from_le_bytes([intensity, intensity, intensity, 0]).to_le_bytes(),
        );
        self.send_packet(controller_id, UPDATE_LEDS, &payload)
    }

    fn read_controller(&mut self, id: u32) -> Result<OpenRgbController> {
        let payload = if self.protocol_version == 0 {
            Vec::new()
        } else {
            self.protocol_version.to_le_bytes().to_vec()
        };
        self.send_packet(id, REQUEST_CONTROLLER_DATA, &payload)?;
        let (response_id, packet_id, payload) = self.read_packet()?;
        if response_id != id || packet_id != REQUEST_CONTROLLER_DATA {
            return Err(Error::OpenRgbProtocol(
                "unexpected controller-data response".into(),
            ));
        }

        let declared_size = read_u32(&payload, 0)? as usize;
        if declared_size != payload.len() {
            return Err(Error::OpenRgbProtocol(
                "controller data size does not match payload".into(),
            ));
        }
        let device_type = read_u32(&payload, 4)?;
        let mut cursor = 8;
        let name = read_string(&payload, &mut cursor)?;
        let vendor = if self.protocol_version >= 1 {
            read_string(&payload, &mut cursor)?
        } else {
            String::new()
        };
        Ok(OpenRgbController {
            id,
            name,
            vendor,
            device_type,
        })
    }

    fn send_packet(&mut self, device_id: u32, packet_id: u32, payload: &[u8]) -> Result<()> {
        if payload.len() > MAX_PACKET_SIZE {
            return Err(Error::OpenRgbProtocol("packet exceeds 8 MiB limit".into()));
        }
        let mut header = [0_u8; HEADER_LEN];
        header[..4].copy_from_slice(MAGIC);
        header[4..8].copy_from_slice(&device_id.to_le_bytes());
        header[8..12].copy_from_slice(&packet_id.to_le_bytes());
        header[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        self.stream.write_all(&header)?;
        self.stream.write_all(payload)?;
        Ok(())
    }

    fn read_packet(&mut self) -> Result<(u32, u32, Vec<u8>)> {
        let mut header = [0_u8; HEADER_LEN];
        self.stream.read_exact(&mut header)?;
        if &header[..4] != MAGIC {
            return Err(Error::OpenRgbProtocol("invalid packet magic".into()));
        }
        let device_id = read_u32(&header, 4)?;
        let packet_id = read_u32(&header, 8)?;
        let size = read_u32(&header, 12)? as usize;
        if size > MAX_PACKET_SIZE {
            return Err(Error::OpenRgbProtocol("packet exceeds 8 MiB limit".into()));
        }
        let mut payload = vec![0; size];
        self.stream.read_exact(&mut payload)?;
        Ok((device_id, packet_id, payload))
    }
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| Error::OpenRgbProtocol("truncated u32 field".into()))?;
    Ok(u32::from_le_bytes(
        value.try_into().expect("checked length"),
    ))
}

fn read_string(bytes: &[u8], cursor: &mut usize) -> Result<String> {
    let len_bytes = bytes
        .get(*cursor..*cursor + 2)
        .ok_or_else(|| Error::OpenRgbProtocol("truncated string length".into()))?;
    let len = u16::from_le_bytes(len_bytes.try_into().expect("checked length")) as usize;
    *cursor += 2;
    if len == 0 {
        return Err(Error::OpenRgbProtocol("zero-length SDK string".into()));
    }
    let raw = bytes
        .get(*cursor..*cursor + len)
        .ok_or_else(|| Error::OpenRgbProtocol("truncated SDK string".into()))?;
    *cursor += len;
    let text = raw
        .strip_suffix(&[0])
        .ok_or_else(|| Error::OpenRgbProtocol("SDK string is not NUL-terminated".into()))?;
    String::from_utf8(text.to_vec())
        .map_err(|_| Error::OpenRgbProtocol("SDK string is not UTF-8".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn connects_negotiates_and_enumerates_fake_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (_, packet, payload) = receive(&mut stream);
            assert_eq!(packet, REQUEST_PROTOCOL_VERSION);
            assert_eq!(payload, CLIENT_PROTOCOL_VERSION.to_le_bytes());
            send(
                &mut stream,
                0,
                REQUEST_PROTOCOL_VERSION,
                &4_u32.to_le_bytes(),
            );

            let (_, packet, payload) = receive(&mut stream);
            assert_eq!(packet, SET_CLIENT_NAME);
            assert_eq!(payload, b"Serra\0");
            let (_, packet, payload) = receive(&mut stream);
            assert_eq!(packet, REQUEST_CONTROLLER_COUNT);
            assert!(payload.is_empty());
            send(
                &mut stream,
                0,
                REQUEST_CONTROLLER_COUNT,
                &1_u32.to_le_bytes(),
            );

            let (id, packet, payload) = receive(&mut stream);
            assert_eq!((id, packet), (0, REQUEST_CONTROLLER_DATA));
            assert_eq!(payload, 4_u32.to_le_bytes());
            let mut data = vec![0; 4];
            data.extend_from_slice(&2_u32.to_le_bytes());
            sdk_string(&mut data, "Test Keyboard");
            sdk_string(&mut data, "Serra Labs");
            let size = data.len() as u32;
            data[..4].copy_from_slice(&size.to_le_bytes());
            send(&mut stream, 0, REQUEST_CONTROLLER_DATA, &data);
        });

        let mut client = OpenRgbClient::connect(address).unwrap();
        assert_eq!(client.protocol_version(), 4);
        assert_eq!(
            client.enumerate_controllers().unwrap(),
            vec![OpenRgbController {
                id: 0,
                name: "Test Keyboard".into(),
                vendor: "Serra Labs".into(),
                device_type: 2,
            }]
        );
        server.join().unwrap();
    }

    fn receive(stream: &mut TcpStream) -> (u32, u32, Vec<u8>) {
        let mut header = [0; HEADER_LEN];
        stream.read_exact(&mut header).unwrap();
        assert_eq!(&header[..4], MAGIC);
        let size = read_u32(&header, 12).unwrap() as usize;
        let mut payload = vec![0; size];
        stream.read_exact(&mut payload).unwrap();
        (
            read_u32(&header, 4).unwrap(),
            read_u32(&header, 8).unwrap(),
            payload,
        )
    }

    fn send(stream: &mut TcpStream, id: u32, packet: u32, payload: &[u8]) {
        let mut header = Vec::from(MAGIC.as_slice());
        header.extend_from_slice(&id.to_le_bytes());
        header.extend_from_slice(&packet.to_le_bytes());
        header.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        stream.write_all(&header).unwrap();
        stream.write_all(payload).unwrap();
    }

    fn sdk_string(buffer: &mut Vec<u8>, value: &str) {
        buffer.extend_from_slice(&((value.len() + 1) as u16).to_le_bytes());
        buffer.extend_from_slice(value.as_bytes());
        buffer.push(0);
    }
}
