//! The frames of Feishu's long connection: the protobuf (proto2) message
//! `pbbp2.Frame` the official SDKs define. Written out by hand, so the build
//! needs no `protoc`.

use prost::Message;

/// A control frame: ping and pong.
pub const METHOD_CONTROL: i32 = 0;
/// A data frame: an event, or a card callback.
pub const METHOD_DATA: i32 = 1;

pub const HEADER_TYPE: &str = "type";
pub const HEADER_MESSAGE_ID: &str = "message_id";
pub const HEADER_SUM: &str = "sum";
pub const HEADER_SEQ: &str = "seq";
pub const HEADER_BIZ_RT: &str = "biz_rt";

#[derive(Clone, PartialEq, Message)]
pub struct Header {
    #[prost(string, required, tag = "1")]
    pub key: String,
    #[prost(string, required, tag = "2")]
    pub value: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Frame {
    #[prost(uint64, required, tag = "1")]
    pub seq_id: u64,
    #[prost(uint64, required, tag = "2")]
    pub log_id: u64,
    #[prost(int32, required, tag = "3")]
    pub service: i32,
    #[prost(int32, required, tag = "4")]
    pub method: i32,
    #[prost(message, repeated, tag = "5")]
    pub headers: Vec<Header>,
    #[prost(string, optional, tag = "6")]
    pub payload_encoding: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub payload_type: Option<String>,
    #[prost(bytes = "vec", optional, tag = "8")]
    pub payload: Option<Vec<u8>>,
    #[prost(string, optional, tag = "9")]
    pub log_id_new: Option<String>,
}

impl Frame {
    /// The ping the client sends every `PingInterval`.
    pub fn ping(service: i32) -> Self {
        Frame {
            method: METHOD_CONTROL,
            service,
            headers: vec![Header {
                key: HEADER_TYPE.into(),
                value: "ping".into(),
            }],
            ..Default::default()
        }
    }

    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|h| h.key == key)
            .map(|h| h.value.as_str())
    }

    fn header_number(&self, key: &str) -> usize {
        self.header(key).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    /// How many frames the payload was cut into; 1 when it was not.
    pub fn parts(&self) -> usize {
        self.header_number(HEADER_SUM).max(1)
    }

    /// This frame's place among them, from 0.
    pub fn part(&self) -> usize {
        self.header_number(HEADER_SEQ)
    }

    /// The answer to a data frame: the same frame, with how long handling
    /// took and the reply in place of the payload.
    pub fn answer(&self, elapsed_ms: u128, reply: Vec<u8>) -> Self {
        let mut frame = self.clone();
        frame.headers.push(Header {
            key: HEADER_BIZ_RT.into(),
            value: elapsed_ms.to_string(),
        });
        frame.payload = Some(reply);
        frame
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, prost::DecodeError> {
        Frame::decode(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let frame = Frame {
            seq_id: 7,
            log_id: 9,
            service: 42,
            method: METHOD_DATA,
            headers: vec![
                Header {
                    key: HEADER_TYPE.into(),
                    value: "event".into(),
                },
                Header {
                    key: HEADER_SUM.into(),
                    value: "2".into(),
                },
                Header {
                    key: HEADER_SEQ.into(),
                    value: "1".into(),
                },
            ],
            payload: Some(b"{}".to_vec()),
            ..Default::default()
        };
        let back = Frame::from_bytes(&frame.to_bytes()).unwrap();
        assert_eq!(back, frame);
        assert_eq!(back.header(HEADER_TYPE), Some("event"));
        assert_eq!((back.parts(), back.part()), (2, 1));
    }

    #[test]
    fn ping_is_a_control_frame() {
        let ping = Frame::from_bytes(&Frame::ping(3).to_bytes()).unwrap();
        assert_eq!((ping.method, ping.service), (METHOD_CONTROL, 3));
        assert_eq!(ping.header(HEADER_TYPE), Some("ping"));
        assert_eq!(ping.parts(), 1);
    }

    #[test]
    fn answer_keeps_the_frame_and_adds_the_time() {
        let frame = Frame {
            seq_id: 1,
            method: METHOD_DATA,
            ..Default::default()
        };
        let answer = frame.answer(12, b"ok".to_vec());
        assert_eq!(answer.seq_id, 1);
        assert_eq!(answer.header(HEADER_BIZ_RT), Some("12"));
        assert_eq!(answer.payload.as_deref(), Some(&b"ok"[..]));
    }
}
