//! Modbus RTU 主站：读保持寄存器。供水质探头等 Modbus 类传感器复用。
//!
//! 帧格式（功能码 0x03）：
//!   请求 = [slave][0x03][start_hi][start_lo][cnt_hi][cnt_lo][crc_lo][crc_hi]
//!   响应 = [slave][0x03][byte_cnt][data...][crc_lo][crc_hi]
//!
//! CRC16 用 Modbus 标准（多项式 0xA001 反射，初值 0xFFFF），低字节在前。

use std::io::{Read, Write};
use std::time::Duration;

/// Modbus RTU CRC16。
pub fn crc16(buf: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in buf {
        crc ^= b as u16;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

pub struct Modbus {
    port: Box<dyn serialport::SerialPort>,
    slave: u8,
}

impl Modbus {
    pub fn open(path: &str, baud: u32, slave: u8) -> anyhow::Result<Self> {
        let port = serialport::new(path, baud)
            .timeout(Duration::from_millis(800))
            .open()?;
        Ok(Self { port, slave })
    }

    /// 读保持寄存器（功能码 0x03），返回数据区原始字节。
    /// 数据区长度 = count * 2 字节；每个寄存器 2 字节（Modbus 大端）。
    pub fn read_holding_raw(&mut self, start: u16, count: u16) -> anyhow::Result<Vec<u8>> {
        let mut req = vec![
            self.slave,
            0x03,
            (start >> 8) as u8,
            start as u8,
            (count >> 8) as u8,
            count as u8,
        ];
        let crc = crc16(&req);
        req.push(crc as u8);
        req.push((crc >> 8) as u8);

        self.port.write_all(&req)?;
        self.port.flush()?;

        let data_len = (count as usize) * 2;
        // 响应 = slave + func + byte_cnt + data + crc(2)
        let total = 3 + data_len + 2;
        let mut resp = vec![0u8; total];
        self.port.read_exact(&mut resp)?;

        if resp[0] != self.slave {
            anyhow::bail!("Modbus 响应从站地址不符: {:#04x}", resp[0]);
        }
        if resp[1] & 0x80 != 0 {
            anyhow::bail!("Modbus 异常响应: func={:#04x} code={:#04x}", resp[1], resp[2]);
        }
        if resp[1] != 0x03 {
            anyhow::bail!("Modbus 功能码不符: {:#04x}", resp[1]);
        }
        if resp[2] as usize != data_len {
            anyhow::bail!("Modbus 字节数不符: 期望 {} 实际 {}", data_len, resp[2]);
        }
        let body = &resp[..total - 2];
        let crc = crc16(body);
        if resp[total - 2] != crc as u8 || resp[total - 1] != (crc >> 8) as u8 {
            anyhow::bail!("Modbus CRC 校验失败");
        }
        Ok(resp[3..3 + data_len].to_vec())
    }
}

/// 从数据区按字节偏移取 IEEE754 float32（小端）。
/// 与 C 版 `*(float*)data` 一致：直接按内存字节序解释，不交换寄存器字节。
pub fn f32_le_at(data: &[u8], byte_off: usize) -> Option<f32> {
    if byte_off + 4 > data.len() {
        return None;
    }
    Some(f32::from_le_bytes([
        data[byte_off],
        data[byte_off + 1],
        data[byte_off + 2],
        data[byte_off + 3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用 C 版 `Vehicle::_read_Cdv` 的真实请求帧做基准：
    /// `{0x06,0x03,0x00,0x32,0x00,0x08,0xE4,0x74}` → CRC 低字节在前 = 0x74E4。
    #[test]
    fn crc16_matches_c_reference_frame() {
        let body = [0x06u8, 0x03, 0x00, 0x32, 0x00, 0x08];
        assert_eq!(crc16(&body), 0x74E4);
    }

    /// 空输入的 CRC（Modbus 规范边界值）。
    #[test]
    fn crc16_empty_is_ffff() {
        assert_eq!(crc16(&[]), 0xFFFF);
    }

    /// 常见 Modbus 测试向量：单字节 0x00 → 0xFFFF... 实际按算法应为 0x4BF3。
    #[test]
    fn crc16_known_vector() {
        // "123456789" ASCII 的 Modbus CRC16 = 0x4B37
        assert_eq!(crc16(b"123456789"), 0x4B37);
    }

    /// LE float 解析：小端 float32。0x41200000 = 10.0f32（大端存储为 00 00 20 41）。
    #[test]
    fn f32_le_at_parses_little_endian() {
        // 10.0f32 的小端字节：00 00 20 41
        let data = [0x00u8, 0x00, 0x20, 0x41];
        let v = f32_le_at(&data, 0).unwrap();
        assert!((v - 10.0).abs() < 1e-6, "期望 10.0，得到 {v}");
    }

    /// 越界偏移返回 None，不 panic。
    #[test]
    fn f32_le_at_out_of_bounds_is_none() {
        let data = [0x00u8, 0x00, 0x20, 0x41];
        assert!(f32_le_at(&data, 1).is_none()); // 偏移1只剩3字节
        assert!(f32_le_at(&data, 4).is_none());
    }

    /// 数据区偏移取值：第2个 float（偏移4）。
    #[test]
    fn f32_le_at_reads_second_slot() {
        let mut data = vec![0u8; 8];
        data[4..8].copy_from_slice(&10.0f32.to_le_bytes());
        let v = f32_le_at(&data, 4).unwrap();
        assert!((v - 10.0).abs() < 1e-6);
    }
}
