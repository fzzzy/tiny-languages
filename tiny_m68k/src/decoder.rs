//! Complete Motorola 68000 user-mode instruction decoder (big-endian).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Byte = 1,
    Word = 2,
    Long = 4,
}

impl Size {
    pub fn bytes(self) -> u32 {
        self as u32
    }

    pub fn bits(self) -> u32 {
        (self as u32) * 8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    T = 0x0,
    F = 0x1,
    Hi = 0x2,
    Ls = 0x3,
    Cc = 0x4,
    Cs = 0x5,
    Ne = 0x6,
    Eq = 0x7,
    Vc = 0x8,
    Vs = 0x9,
    Pl = 0xA,
    Mi = 0xB,
    Ge = 0xC,
    Lt = 0xD,
    Gt = 0xE,
    Le = 0xF,
}

impl Cond {
    pub fn from_bits(bits: u16) -> Self {
        match bits & 0xF {
            0x0 => Self::T,
            0x1 => Self::F,
            0x2 => Self::Hi,
            0x3 => Self::Ls,
            0x4 => Self::Cc,
            0x5 => Self::Cs,
            0x6 => Self::Ne,
            0x7 => Self::Eq,
            0x8 => Self::Vc,
            0x9 => Self::Vs,
            0xA => Self::Pl,
            0xB => Self::Mi,
            0xC => Self::Ge,
            0xD => Self::Lt,
            0xE => Self::Gt,
            _ => Self::Le,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ea {
    DataReg(u8),
    AddrReg(u8),
    AddrInd(u8),
    AddrPostInc(u8),
    AddrPreDec(u8),
    AddrDisp(u8, i16),
    AddrIdx {
        base: u8,
        disp: i8,
        idx_is_addr: bool,
        idx_reg: u8,
        idx_long: bool,
    },
    Abs(u32),
    PcDisp(u32),
    PcIdx {
        base_pc: u32,
        disp: i8,
        idx_is_addr: bool,
        idx_reg: u8,
        idx_long: bool,
    },
    Imm(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftKind {
    Asl,
    Asr,
    Lsl,
    Lsr,
    Rol,
    Ror,
    Roxl,
    Roxr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOp {
    Tst,
    Chg,
    Clr,
    Set,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AluOp {
    Add,
    Sub,
    And,
    Or,
    Eor,
    Cmp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsnKind {
    Move {
        size: Size,
        src: Ea,
        dst: Ea,
    },
    Movea {
        size: Size,
        src: Ea,
        dst_an: u8,
    },
    Moveq {
        imm: i8,
        dst_dn: u8,
    },
    Movem {
        to_mem: bool,
        size: Size,
        mask: u16,
        ea: Ea,
    },
    Lea {
        src: Ea,
        dst_an: u8,
    },
    /// `CHK.W <ea>, Dn` (Lisa/MPW Pascal array bounds check)
    Chk {
        src: Ea,
        dst_dn: u8,
    },
    /// `ORI/ANDI/EORI #imm, CCR` (`0x003C`, `0x023C`, `0x0A3C`)
    CcrImm {
        op: AluOp,
        imm: u8,
    },
    /// `MOVE SR, <ea>` (`0x40C0..0x40FF`)
    MoveFromSr {
        dst: Ea,
    },
    /// `MOVE <ea>, CCR` (`0x44C0..0x44FF`) / `MOVE <ea>, SR` (`0x46C0..0x46FF`)
    MoveToSr {
        src: Ea,
    },
    Pea {
        src: Ea,
    },
    Link {
        an: u8,
        disp: i16,
    },
    Unlk {
        an: u8,
    },
    Clr {
        size: Size,
        dst: Ea,
    },
    Tst {
        size: Size,
        src: Ea,
    },
    Neg {
        size: Size,
        dst: Ea,
    },
    Negx {
        size: Size,
        dst: Ea,
    },
    Not {
        size: Size,
        dst: Ea,
    },
    Ext {
        size: Size,
        dn: u8,
    },
    Swap {
        dn: u8,
    },
    Exg {
        rx: u8,
        rx_addr: bool,
        ry: u8,
        ry_addr: bool,
    },
    Alu {
        op: AluOp,
        size: Size,
        src: Ea,
        dst: Ea,
    },
    Adda {
        size: Size,
        src: Ea,
        dst_an: u8,
    },
    Suba {
        size: Size,
        src: Ea,
        dst_an: u8,
    },
    Cmpa {
        size: Size,
        src: Ea,
        dst_an: u8,
    },
    Addx {
        size: Size,
        src_dn: u8,
        dst_dn: u8,
        mem: bool,
    },
    Subx {
        size: Size,
        src_dn: u8,
        dst_dn: u8,
        mem: bool,
    },
    Mulu {
        src: Ea,
        dst_dn: u8,
    },
    Muls {
        src: Ea,
        dst_dn: u8,
    },
    Divu {
        src: Ea,
        dst_dn: u8,
    },
    Divs {
        src: Ea,
        dst_dn: u8,
    },
    ShiftReg {
        kind: ShiftKind,
        size: Size,
        count_reg: Option<u8>,
        count_imm: u8,
        dst_dn: u8,
    },
    ShiftMem {
        kind: ShiftKind,
        dst: Ea,
    },
    Bit {
        op: BitOp,
        bit_src: Ea,
        dst: Ea,
    },
    Scc {
        cond: Cond,
        dst: Ea,
    },
    Bra {
        target: u32,
    },
    Bsr {
        target: u32,
    },
    Bcc {
        cond: Cond,
        target: u32,
    },
    Dbcc {
        cond: Cond,
        dn: u8,
        target: u32,
    },
    Jmp {
        target: Ea,
    },
    Jsr {
        target: Ea,
    },
    Rts,
    /// `RTE` (`0x4E73`) / `RTR` (`0x4E77`): pop 16-bit SR/CCR, then pop 32-bit return PC
    Rte,
    Nop,
    Trap {
        vector: u8,
    },
    ATrap {
        word: u16,
    },
    /// Consulair Mac C self-modifying `OSCall(D0=pb, D2=trapWord)` library stub (`41FA 0006 3082 2040 0000 4E75`)
    ConsulairOsCall,
    /// THINK C / LightspeedC stack-assembled OS trap (`3F3C 4E75 3F01 4E97 588F`: D1=trapWord, A0=pb)
    StackOsCall,
    Illegal {
        word: u16,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedInsn {
    pub pc: u32,
    pub len: u32,
    pub kind: InsnKind,
}

struct Reader<'a> {
    bytes: &'a [u8],
    base: u32,
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], base: u32, pc: u32) -> Option<Self> {
        let off = pc.checked_sub(base)? as usize;
        if off + 2 > bytes.len() {
            return None;
        }
        Some(Self {
            bytes,
            base,
            pos: off,
        })
    }

    fn cur_pc(&self) -> u32 {
        self.base + (self.pos as u32)
    }

    fn read_u16(&mut self) -> Option<u16> {
        if self.pos + 2 > self.bytes.len() {
            return None;
        }
        let v = u16::from_be_bytes([self.bytes[self.pos], self.bytes[self.pos + 1]]);
        self.pos += 2;
        Some(v)
    }

    fn read_i16(&mut self) -> Option<i16> {
        Some(self.read_u16()? as i16)
    }

    fn read_u32(&mut self) -> Option<u32> {
        if self.pos + 4 > self.bytes.len() {
            return None;
        }
        let v = u32::from_be_bytes([
            self.bytes[self.pos],
            self.bytes[self.pos + 1],
            self.bytes[self.pos + 2],
            self.bytes[self.pos + 3],
        ]);
        self.pos += 4;
        Some(v)
    }

    fn read_imm(&mut self, size: Size) -> Option<u32> {
        match size {
            Size::Byte => Some(u32::from(self.read_u16()? & 0xFF)),
            Size::Word => Some(u32::from(self.read_u16()?)),
            Size::Long => self.read_u32(),
        }
    }

    fn read_ea(&mut self, mode: u16, reg: u16, size: Size) -> Option<Ea> {
        let r = (reg & 7) as u8;
        match mode & 7 {
            0 => Some(Ea::DataReg(r)),
            1 => Some(Ea::AddrReg(r)),
            2 => Some(Ea::AddrInd(r)),
            3 => Some(Ea::AddrPostInc(r)),
            4 => Some(Ea::AddrPreDec(r)),
            5 => Some(Ea::AddrDisp(r, self.read_i16()?)),
            6 => {
                let ext = self.read_u16()?;
                Some(Ea::AddrIdx {
                    base: r,
                    disp: (ext & 0xFF) as i8,
                    idx_is_addr: (ext & 0x8000) != 0,
                    idx_reg: ((ext >> 12) & 7) as u8,
                    idx_long: (ext & 0x0800) != 0,
                })
            }
            7 => match r {
                0 => {
                    let w = self.read_i16()?;
                    Some(Ea::Abs(i32::from(w) as u32))
                }
                1 => Some(Ea::Abs(self.read_u32()?)),
                2 => {
                    let ext_pc = self.cur_pc();
                    let disp = self.read_i16()?;
                    Some(Ea::PcDisp(ext_pc.wrapping_add(i32::from(disp) as u32)))
                }
                3 => {
                    let ext_pc = self.cur_pc();
                    let ext = self.read_u16()?;
                    Some(Ea::PcIdx {
                        base_pc: ext_pc,
                        disp: (ext & 0xFF) as i8,
                        idx_is_addr: (ext & 0x8000) != 0,
                        idx_reg: ((ext >> 12) & 7) as u8,
                        idx_long: (ext & 0x0800) != 0,
                    })
                }
                4 => Some(Ea::Imm(self.read_imm(size)?)),
                _ => None,
            },
            _ => unreachable!(),
        }
    }
}

fn decode_size2(bits: u16) -> Option<Size> {
    match bits & 3 {
        0 => Some(Size::Byte),
        1 => Some(Size::Word),
        2 => Some(Size::Long),
        _ => None,
    }
}

pub fn decode_insn(seg_bytes: &[u8], seg_base: u32, pc: u32) -> Option<DecodedInsn> {
    let mut r = Reader::new(seg_bytes, seg_base, pc)?;
    let start_pos = r.pos;
    // Detect Consulair Mac C dynamic OS trap helpers (v1..v4):
    //   12B: `41FA 0006 3082 2040 0000 4E75`
    //   14B: `41FA 0008 3082 2040 3003 0000 4E75` (also loads D0 = D3 before trap)
    if start_pos + 12 <= seg_bytes.len()
        && seg_bytes[start_pos..start_pos + 12]
            == [
                0x41, 0xFA, 0x00, 0x06, 0x30, 0x82, 0x20, 0x40, 0x00, 0x00, 0x4E, 0x75,
            ]
    {
        return Some(DecodedInsn {
            pc,
            len: 12,
            kind: InsnKind::ConsulairOsCall,
        });
    }
    if start_pos + 14 <= seg_bytes.len()
        && seg_bytes[start_pos..start_pos + 14]
            == [
                0x41, 0xFA, 0x00, 0x08, 0x30, 0x82, 0x20, 0x40, 0x30, 0x03, 0x00, 0x00, 0x4E, 0x75,
            ]
    {
        return Some(DecodedInsn {
            pc,
            len: 14,
            kind: InsnKind::ConsulairOsCall,
        });
    }
    // Detect THINK C / LightspeedC stack-assembled PB* OS trap dispatcher:
    //   10B: `3F3C 4E75 3F01 4E97 588F` (MOVE.W #$4E75,-(SP); MOVE.W D1,-(SP); JSR (SP); ADDQ.L #4,SP)
    if start_pos + 10 <= seg_bytes.len()
        && seg_bytes[start_pos..start_pos + 10]
            == [0x3F, 0x3C, 0x4E, 0x75, 0x3F, 0x01, 0x4E, 0x97, 0x58, 0x8F]
    {
        return Some(DecodedInsn {
            pc,
            len: 10,
            kind: InsnKind::StackOsCall,
        });
    }
    let op = r.read_u16()?;
    let hi = (op >> 12) & 0xF;

    let kind = match hi {
        0xA => InsnKind::ATrap { word: op },

        0x0 => {
            if op == 0x003C
                || op == 0x023C
                || op == 0x0A3C
                || op == 0x007C
                || op == 0x027C
                || op == 0x0A7C
            {
                let imm = (r.read_u16()? & 0x1F) as u8;
                let alu = match op & 0x0F00 {
                    0x0000 => AluOp::Or,
                    0x0200 => AluOp::And,
                    _ => AluOp::Eor,
                };
                InsnKind::CcrImm { op: alu, imm }
            } else if (op & 0x0100) != 0 {
                let dn = ((op >> 9) & 7) as u8;
                let bop = match (op >> 6) & 3 {
                    0 => BitOp::Tst,
                    1 => BitOp::Chg,
                    2 => BitOp::Clr,
                    _ => BitOp::Set,
                };
                let dst = r.read_ea((op >> 3) & 7, op & 7, Size::Byte)?;
                InsnKind::Bit {
                    op: bop,
                    bit_src: Ea::DataReg(dn),
                    dst,
                }
            } else if ((op >> 8) & 0xF) == 0x8 {
                let bop = match (op >> 6) & 3 {
                    0 => BitOp::Tst,
                    1 => BitOp::Chg,
                    2 => BitOp::Clr,
                    _ => BitOp::Set,
                };
                let bit_imm = u32::from(r.read_u16()? & 0xFF);
                let dst = r.read_ea((op >> 3) & 7, op & 7, Size::Byte)?;
                InsnKind::Bit {
                    op: bop,
                    bit_src: Ea::Imm(bit_imm),
                    dst,
                }
            } else {
                let alu = match (op >> 9) & 7 {
                    0 => AluOp::Or,
                    1 => AluOp::And,
                    2 => AluOp::Sub,
                    3 => AluOp::Add,
                    5 => AluOp::Eor,
                    6 => AluOp::Cmp,
                    _ => {
                        return Some(DecodedInsn {
                            pc,
                            len: 2,
                            kind: InsnKind::Illegal { word: op },
                        });
                    }
                };
                let size = decode_size2((op >> 6) & 3)?;
                let imm = r.read_imm(size)?;
                let dst = r.read_ea((op >> 3) & 7, op & 7, size)?;
                InsnKind::Alu {
                    op: alu,
                    size,
                    src: Ea::Imm(imm),
                    dst,
                }
            }
        }

        0x1..=0x3 => {
            let size = match hi {
                0x1 => Size::Byte,
                0x2 => Size::Long,
                _ => Size::Word,
            };
            let src = r.read_ea((op >> 3) & 7, op & 7, size)?;
            let dst_mode = (op >> 6) & 7;
            let dst_reg = (op >> 9) & 7;
            if dst_mode == 1 {
                InsnKind::Movea {
                    size,
                    src,
                    dst_an: dst_reg as u8,
                }
            } else {
                let dst = r.read_ea(dst_mode, dst_reg, size)?;
                InsnKind::Move { size, src, dst }
            }
        }

        0x4 => {
            if op == 0x4E71 || op == 0x4E76 {
                // NOP & TRAPV
                InsnKind::Nop
            } else if op == 0x4E75 {
                InsnKind::Rts
            } else if op == 0x4E73 || op == 0x4E77 {
                InsnKind::Rte
            } else if op == 0x4AFC {
                InsnKind::Illegal { word: op }
            } else if (op & 0xFFF0) == 0x4E40 {
                InsnKind::Trap {
                    vector: (op & 0xF) as u8,
                }
            } else if (op & 0xFFF8) == 0x4E50 {
                InsnKind::Link {
                    an: (op & 7) as u8,
                    disp: r.read_i16()?,
                }
            } else if (op & 0xFFF8) == 0x4E58 {
                InsnKind::Unlk { an: (op & 7) as u8 }
            } else if (op & 0xFFC0) == 0x4E80 {
                InsnKind::Jsr {
                    target: r.read_ea((op >> 3) & 7, op & 7, Size::Long)?,
                }
            } else if (op & 0xFFC0) == 0x40C0 {
                InsnKind::MoveFromSr {
                    dst: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                }
            } else if (op & 0xFFC0) == 0x44C0 || (op & 0xFFC0) == 0x46C0 {
                InsnKind::MoveToSr {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                }
            } else if (op & 0xFFC0) == 0x4EC0 {
                InsnKind::Jmp {
                    target: r.read_ea((op >> 3) & 7, op & 7, Size::Long)?,
                }
            } else if (op & 0x01C0) == 0x01C0 {
                InsnKind::Lea {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Long)?,
                    dst_an: ((op >> 9) & 7) as u8,
                }
            } else if (op & 0x01C0) == 0x0180 {
                InsnKind::Chk {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                    dst_dn: ((op >> 9) & 7) as u8,
                }
            } else if (op & 0xFFF8) == 0x4840 {
                InsnKind::Swap { dn: (op & 7) as u8 }
            } else if (op & 0xFFC0) == 0x4840 {
                InsnKind::Pea {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Long)?,
                }
            } else if (op & 0xFFF8) == 0x4880 {
                InsnKind::Ext {
                    size: Size::Word,
                    dn: (op & 7) as u8,
                }
            } else if (op & 0xFFF8) == 0x48C0 {
                InsnKind::Ext {
                    size: Size::Long,
                    dn: (op & 7) as u8,
                }
            } else if (op & 0xFB80) == 0x4880 {
                let to_mem = (op & 0x0400) == 0;
                let size = if (op & 0x0040) != 0 {
                    Size::Long
                } else {
                    Size::Word
                };
                let mask = r.read_u16()?;
                let ea = r.read_ea((op >> 3) & 7, op & 7, size)?;
                InsnKind::Movem {
                    to_mem,
                    size,
                    mask,
                    ea,
                }
            } else if (op & 0xFF00) == 0x4200 {
                let size = decode_size2((op >> 6) & 3)?;
                InsnKind::Clr {
                    size,
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            } else if (op & 0xFF00) == 0x4000 {
                let size = decode_size2((op >> 6) & 3)?;
                InsnKind::Negx {
                    size,
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            } else if (op & 0xFF00) == 0x4400 {
                let size = decode_size2((op >> 6) & 3)?;
                InsnKind::Neg {
                    size,
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            } else if (op & 0xFF00) == 0x4600 {
                let size = decode_size2((op >> 6) & 3)?;
                InsnKind::Not {
                    size,
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            } else if (op & 0xFF00) == 0x4A00 {
                let size = decode_size2((op >> 6) & 3)?;
                InsnKind::Tst {
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            } else {
                InsnKind::Illegal { word: op }
            }
        }

        0x5 => {
            if ((op >> 6) & 3) == 3 {
                let cond = Cond::from_bits((op >> 8) & 0xF);
                if ((op >> 3) & 7) == 1 {
                    let ext_pc = r.cur_pc();
                    let disp = r.read_i16()?;
                    InsnKind::Dbcc {
                        cond,
                        dn: (op & 7) as u8,
                        target: ext_pc.wrapping_add(i32::from(disp) as u32),
                    }
                } else {
                    InsnKind::Scc {
                        cond,
                        dst: r.read_ea((op >> 3) & 7, op & 7, Size::Byte)?,
                    }
                }
            } else {
                let size = decode_size2((op >> 6) & 3)?;
                let mut imm = u32::from((op >> 9) & 7);
                if imm == 0 {
                    imm = 8;
                }
                let is_sub = (op & 0x0100) != 0;
                let mode = (op >> 3) & 7;
                let reg = (op & 7) as u8;
                if mode == 1 {
                    if is_sub {
                        InsnKind::Suba {
                            size: Size::Long,
                            src: Ea::Imm(imm),
                            dst_an: reg,
                        }
                    } else {
                        InsnKind::Adda {
                            size: Size::Long,
                            src: Ea::Imm(imm),
                            dst_an: reg,
                        }
                    }
                } else {
                    let dst = r.read_ea(mode, u16::from(reg), size)?;
                    InsnKind::Alu {
                        op: if is_sub { AluOp::Sub } else { AluOp::Add },
                        size,
                        src: Ea::Imm(imm),
                        dst,
                    }
                }
            }
        }

        0x6 => {
            let cond_bits = (op >> 8) & 0xF;
            let disp8 = (op & 0xFF) as i8;
            let ext_pc = r.cur_pc();
            let disp = if disp8 == 0 {
                i32::from(r.read_i16()?)
            } else {
                i32::from(disp8)
            };
            let target = ext_pc.wrapping_add(disp as u32);
            match cond_bits {
                0x0 => InsnKind::Bra { target },
                0x1 => InsnKind::Bsr { target },
                c => InsnKind::Bcc {
                    cond: Cond::from_bits(c),
                    target,
                },
            }
        }

        0x7 => InsnKind::Moveq {
            imm: (op & 0xFF) as i8,
            dst_dn: ((op >> 9) & 7) as u8,
        },

        0x8 => {
            let opmode = (op >> 6) & 7;
            let dn = ((op >> 9) & 7) as u8;
            match opmode {
                3 => InsnKind::Divu {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                    dst_dn: dn,
                },
                7 => InsnKind::Divs {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                    dst_dn: dn,
                },
                0..=2 => {
                    let size = decode_size2(opmode)?;
                    let src = r.read_ea((op >> 3) & 7, op & 7, size)?;
                    InsnKind::Alu {
                        op: AluOp::Or,
                        size,
                        src,
                        dst: Ea::DataReg(dn),
                    }
                }
                4..=6 => {
                    let size = decode_size2(opmode - 4)?;
                    let dst = r.read_ea((op >> 3) & 7, op & 7, size)?;
                    InsnKind::Alu {
                        op: AluOp::Or,
                        size,
                        src: Ea::DataReg(dn),
                        dst,
                    }
                }
                _ => InsnKind::Illegal { word: op },
            }
        }

        0x9 => {
            let opmode = (op >> 6) & 7;
            let reg = ((op >> 9) & 7) as u8;
            if opmode == 3 || opmode == 7 {
                let size = if opmode == 3 { Size::Word } else { Size::Long };
                InsnKind::Suba {
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    dst_an: reg,
                }
            } else if opmode >= 4 && ((op >> 4) & 3) == 0 {
                let size = decode_size2(opmode - 4)?;
                InsnKind::Subx {
                    size,
                    src_dn: (op & 7) as u8,
                    dst_dn: reg,
                    mem: (op & 8) != 0,
                }
            } else if opmode <= 2 {
                let size = decode_size2(opmode)?;
                InsnKind::Alu {
                    op: AluOp::Sub,
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    dst: Ea::DataReg(reg),
                }
            } else {
                let size = decode_size2(opmode - 4)?;
                InsnKind::Alu {
                    op: AluOp::Sub,
                    size,
                    src: Ea::DataReg(reg),
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            }
        }

        0xB => {
            let opmode = (op >> 6) & 7;
            let reg = ((op >> 9) & 7) as u8;
            if opmode == 3 || opmode == 7 {
                let size = if opmode == 3 { Size::Word } else { Size::Long };
                InsnKind::Cmpa {
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    dst_an: reg,
                }
            } else if opmode <= 2 {
                let size = decode_size2(opmode)?;
                InsnKind::Alu {
                    op: AluOp::Cmp,
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    dst: Ea::DataReg(reg),
                }
            } else if ((op >> 3) & 7) == 1 {
                let size = decode_size2(opmode - 4)?;
                InsnKind::Alu {
                    op: AluOp::Cmp,
                    size,
                    src: Ea::AddrPostInc((op & 7) as u8),
                    dst: Ea::AddrPostInc(reg),
                }
            } else {
                let size = decode_size2(opmode - 4)?;
                InsnKind::Alu {
                    op: AluOp::Eor,
                    size,
                    src: Ea::DataReg(reg),
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            }
        }

        0xC => {
            let opmode = (op >> 6) & 7;
            let reg = ((op >> 9) & 7) as u8;
            match opmode {
                3 => InsnKind::Mulu {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                    dst_dn: reg,
                },
                7 => InsnKind::Muls {
                    src: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                    dst_dn: reg,
                },
                5 if ((op >> 3) & 7) == 0 => InsnKind::Exg {
                    rx: reg,
                    rx_addr: false,
                    ry: (op & 7) as u8,
                    ry_addr: false,
                },
                5 if ((op >> 3) & 7) == 1 => InsnKind::Exg {
                    rx: reg,
                    rx_addr: true,
                    ry: (op & 7) as u8,
                    ry_addr: true,
                },
                6 if ((op >> 3) & 7) == 1 => InsnKind::Exg {
                    rx: reg,
                    rx_addr: false,
                    ry: (op & 7) as u8,
                    ry_addr: true,
                },
                0..=2 => {
                    let size = decode_size2(opmode)?;
                    InsnKind::Alu {
                        op: AluOp::And,
                        size,
                        src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                        dst: Ea::DataReg(reg),
                    }
                }
                4..=6 => {
                    let size = decode_size2(opmode - 4)?;
                    InsnKind::Alu {
                        op: AluOp::And,
                        size,
                        src: Ea::DataReg(reg),
                        dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    }
                }
                _ => InsnKind::Illegal { word: op },
            }
        }

        0xD => {
            let opmode = (op >> 6) & 7;
            let reg = ((op >> 9) & 7) as u8;
            if opmode == 3 || opmode == 7 {
                let size = if opmode == 3 { Size::Word } else { Size::Long };
                InsnKind::Adda {
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    dst_an: reg,
                }
            } else if opmode >= 4 && ((op >> 4) & 3) == 0 {
                let size = decode_size2(opmode - 4)?;
                InsnKind::Addx {
                    size,
                    src_dn: (op & 7) as u8,
                    dst_dn: reg,
                    mem: (op & 8) != 0,
                }
            } else if opmode <= 2 {
                let size = decode_size2(opmode)?;
                InsnKind::Alu {
                    op: AluOp::Add,
                    size,
                    src: r.read_ea((op >> 3) & 7, op & 7, size)?,
                    dst: Ea::DataReg(reg),
                }
            } else {
                let size = decode_size2(opmode - 4)?;
                InsnKind::Alu {
                    op: AluOp::Add,
                    size,
                    src: Ea::DataReg(reg),
                    dst: r.read_ea((op >> 3) & 7, op & 7, size)?,
                }
            }
        }

        0xE => {
            let left = (op & 0x0100) != 0;
            if ((op >> 6) & 3) == 3 {
                let kind = match ((op >> 9) & 3, left) {
                    (0, true) => ShiftKind::Asl,
                    (0, false) => ShiftKind::Asr,
                    (1, true) => ShiftKind::Lsl,
                    (1, false) => ShiftKind::Lsr,
                    (2, true) => ShiftKind::Roxl,
                    (2, false) => ShiftKind::Roxr,
                    (3, true) => ShiftKind::Rol,
                    (3, false) => ShiftKind::Ror,
                    _ => {
                        return Some(DecodedInsn {
                            pc,
                            len: 2,
                            kind: InsnKind::Illegal { word: op },
                        });
                    }
                };
                InsnKind::ShiftMem {
                    kind,
                    dst: r.read_ea((op >> 3) & 7, op & 7, Size::Word)?,
                }
            } else {
                let size = decode_size2((op >> 6) & 3)?;
                let kind = match ((op >> 3) & 3, left) {
                    (0, true) => ShiftKind::Asl,
                    (0, false) => ShiftKind::Asr,
                    (1, true) => ShiftKind::Lsl,
                    (1, false) => ShiftKind::Lsr,
                    (2, true) => ShiftKind::Roxl,
                    (2, false) => ShiftKind::Roxr,
                    (3, true) => ShiftKind::Rol,
                    (3, false) => ShiftKind::Ror,
                    _ => {
                        return Some(DecodedInsn {
                            pc,
                            len: 2,
                            kind: InsnKind::Illegal { word: op },
                        });
                    }
                };
                let ir = (op & 0x0020) != 0;
                let cnt = ((op >> 9) & 7) as u8;
                InsnKind::ShiftReg {
                    kind,
                    size,
                    count_reg: if ir { Some(cnt) } else { None },
                    count_imm: if ir {
                        0
                    } else if cnt == 0 {
                        8
                    } else {
                        cnt
                    },
                    dst_dn: (op & 7) as u8,
                }
            }
        }

        _ => InsnKind::Illegal { word: op },
    };

    Some(DecodedInsn {
        pc,
        len: (r.pos - start_pos) as u32,
        kind,
    })
}
