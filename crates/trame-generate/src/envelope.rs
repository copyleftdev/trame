/// Tracks and auto-increments control numbers for ISA, GS, and ST envelopes.
#[derive(Debug, Clone)]
pub struct ControlNumbers {
    isa: u64,
    gs: u64,
    st: u64,
}

impl ControlNumbers {
    /// Create control numbers starting at 1.
    pub fn new() -> Self {
        Self {
            isa: 1,
            gs: 1,
            st: 1,
        }
    }

    /// Start from specific control numbers.
    pub fn starting_at(isa: u64, gs: u64, st: u64) -> Self {
        Self { isa, gs, st }
    }

    /// Return the next ISA control number (9-digit zero-padded) and increment.
    pub fn next_isa(&mut self) -> String {
        let num = self.isa;
        self.isa += 1;
        format!("{num:09}")
    }

    /// Return the next GS control number and increment.
    pub fn next_gs(&mut self) -> String {
        let num = self.gs;
        self.gs += 1;
        num.to_string()
    }

    /// Return the next ST control number (4-digit zero-padded) and increment.
    pub fn next_st(&mut self) -> String {
        let num = self.st;
        self.st += 1;
        format!("{num:04}")
    }
}

impl Default for ControlNumbers {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_starts_at_one() {
        let c = ControlNumbers::new();
        assert_eq!(c.isa, 1);
        assert_eq!(c.gs, 1);
        assert_eq!(c.st, 1);
    }

    #[test]
    fn next_isa_pads_to_9_digits() {
        let mut c = ControlNumbers::new();
        assert_eq!(c.next_isa(), "000000001");
        assert_eq!(c.next_isa(), "000000002");
    }

    #[test]
    fn next_gs_increments() {
        let mut c = ControlNumbers::new();
        assert_eq!(c.next_gs(), "1");
        assert_eq!(c.next_gs(), "2");
    }

    #[test]
    fn next_st_pads_to_4_digits() {
        let mut c = ControlNumbers::new();
        assert_eq!(c.next_st(), "0001");
        assert_eq!(c.next_st(), "0002");
    }

    #[test]
    fn starting_at_custom_values() {
        let mut c = ControlNumbers::starting_at(100, 50, 10);
        assert_eq!(c.next_isa(), "000000100");
        assert_eq!(c.next_gs(), "50");
        assert_eq!(c.next_st(), "0010");
    }
}
