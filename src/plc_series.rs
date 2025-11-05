#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PLCSeries {
    Q,
    R,
}
impl PLCSeries {
    /// Parse PLC series from string like "Q" or "R".
    pub fn from_str(s: &str) -> Option<PLCSeries> {
        match s {
            "Q" | "q" => Some(PLCSeries::Q),
            "R" | "r" => Some(PLCSeries::R),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            PLCSeries::Q => "Q",
            PLCSeries::R => "R",
        }
    }
}


// 将来用
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MelsecQSeriesModelName {
    Q100UDEHCPU,
    Q50UDEHCPU,
    Q26UDEHCPU,
    Q26UDHCPU,
    Q20UDEHCPU,
    Q20UDHCPU,
    Q13UDEHCPU,
    Q13UDHCPU,
    Q10UDEHCPU,
    Q10UDHCPU,
    Q06UDEHCPU,
    Q06UDHCPU,
    Q04UDEHCPU,
    Q04UDHCPU,
    Q03UDECPU,
    Q03UDCPU,
    Q02UCPU,
    Q01UCPU,
    Q00UCPU,
    Q00UJCPU

}

// 将来用
pub enum MelsecRSeriesModelName {
    R00CPU,
    R01CPU,
    R02CPU,
    R04CPU,
    R08CPU,
    R16CPU,
    R32CPU,
    R120CPU,
    R04ENCPU,
    R08ENCPU,
    R16ENCPU,
    R32ENCPU,
    R120ENCPU,
    R08PCPU,
    R16PCPU,
    R32PCPU,
    R120PCPU,
}
