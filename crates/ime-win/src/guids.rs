use windows_core::GUID;

/// Unique CLSID for JyutIME TSF Text Service.
pub const CLSID_JYUTIME: GUID = GUID::from_u128(0x7c8e4d12_9f3a_4b56_a21e_6d0c8b4f9e21);

/// Unique Language Profile GUID (zh-HK / Cantonese).
pub const GUID_PROFILE_CANTONESE: GUID = GUID::from_u128(0x3a91c5b4_2e7d_4f08_9c61_8b4e2a7d5c33);

/// Display attribute GUID for inline composing preedit (dotted underline).
pub const GUID_DISPLAY_ATTR_INPUT: GUID = GUID::from_u128(0x9b4d7e13_2c5a_41f8_8e12_5a6b7c8d9e01);

/// Hong Kong SAR Traditional Chinese (zh-HK).
pub const LANGID_ZH_HK: u16 = 0x0C04;

pub const IME_NAME: &str = "JyutIME 粵拼";
pub const IME_CLASS_NAME: &str = "JyutIMECandidateWindow";
