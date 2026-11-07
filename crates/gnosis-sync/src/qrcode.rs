//! Gerador de QR Code vetorial e matricial em Safe Rust puro (ISO/IEC 18004).
//!
//! Especializado para pareamento P2P instantâneo móvel sem dependências externas.
//! Implementação 100% segura sem `unsafe`, sem `unwrap()` e sem `panic`.

#![deny(unsafe_code)]

/// Representação matricial de um QR Code Version 1 (21x21 módulos) com correção de erro M (15%).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrCode {
    pub size: usize,
    pub modules: Vec<Vec<bool>>,
}

impl QrCode {
    /// Codifica uma string de texto (ex: código de pareamento `GNO-XXXX-XXXX`) em um QR Code 21x21.
    pub fn encode_text(text: &str) -> Result<Self, String> {
        let bytes = text.as_bytes();
        if bytes.len() > 14 {
            return Err(format!(
                "Tamanho do texto ({}) excede a capacidade do QR Version 1-M (máximo 14 bytes)",
                bytes.len()
            ));
        }

        let (exp, log) = init_gf256();

        // 1. Bitstream de dados no modo Byte (0100) com indicador de contagem de 8 bits
        let mut bits = Vec::with_capacity(128);
        push_bits(&mut bits, 0b0100, 4); // Indicador de modo Byte
        push_bits(&mut bits, bytes.len() as u32, 8); // Contagem de caracteres

        for &b in bytes {
            push_bits(&mut bits, b as u32, 8);
        }

        // Terminador de até 4 zeros
        let remaining_to_128 = 128usize.saturating_sub(bits.len());
        let terminator_bits = remaining_to_128.min(4);
        for _ in 0..terminator_bits {
            bits.push(false);
        }

        // Preenche com zeros até o próximo limite de byte (múltiplo de 8)
        while bits.len() % 8 != 0 && bits.len() < 128 {
            bits.push(false);
        }

        // Converte bits para codewords de dados (16 bytes para V1-M)
        let mut data_codewords = Vec::with_capacity(16);
        for chunk in bits.chunks(8) {
            let mut byte = 0u8;
            for &bit in chunk {
                byte = (byte << 1) | (if bit { 1 } else { 0 });
            }
            data_codewords.push(byte);
        }

        // Bytes de preenchimento alternados (0xEC e 0x11) até completar 16 codewords
        let pad_bytes = [0xEC, 0x11];
        let mut pad_idx = 0;
        while data_codewords.len() < 16 {
            data_codewords.push(pad_bytes[pad_idx % 2]);
            pad_idx += 1;
        }

        // 2. Calcula 10 codewords de correção de erro Reed-Solomon (V1-M totaliza 26 codewords)
        let ec_codewords = compute_error_correction(&data_codewords, 10, &exp, &log);

        let mut all_codewords = data_codewords;
        all_codewords.extend(ec_codewords);

        // 3. Monta a matriz 21x21 com padrões funcionais (Finders, Separators, Timing, Dark Module)
        let size = 21;
        let mut modules = vec![vec![false; size]; size];
        let mut is_function = vec![vec![false; size]; size];

        // Finder Patterns (7x7) nos cantos superior-esquerdo, superior-direito e inferior-esquerdo
        place_finder(&mut modules, &mut is_function, 0, 0);
        place_finder(&mut modules, &mut is_function, 0, 14);
        place_finder(&mut modules, &mut is_function, 14, 0);

        // Separadores de 1 módulo ao redor dos Finders
        place_separators(&mut modules, &mut is_function);

        // Timing Patterns na linha 6 e coluna 6
        for i in 8..13 {
            let val = (i % 2) == 0;
            modules[6][i] = val;
            is_function[6][i] = true;
            modules[i][6] = val;
            is_function[i][6] = true;
        }

        // Dark Module em (row 13, col 8)
        modules[13][8] = true;
        is_function[13][8] = true;

        // Reserva áreas de Informação de Formato ao redor dos Finders
        reserve_format_info(&mut is_function);

        // 4. Colocação dos dados em ziguezague (2 colunas por vez) com Máscara 0 ((row + col) % 2 == 0)
        let mut all_bits = Vec::with_capacity(208);
        for &cw in &all_codewords {
            push_bits(&mut all_bits, cw as u32, 8);
        }

        let mut bit_idx = 0;
        let mut col = (size - 1) as i32;
        let mut going_up = true;

        while col > 0 {
            if col == 6 {
                // Pula a coluna do Timing Pattern
                col -= 1;
            }

            let row_range: Vec<usize> = if going_up {
                (0..size).rev().collect()
            } else {
                (0..size).collect()
            };

            for row in row_range {
                for c_offset in [0, 1] {
                    let c = (col - c_offset) as usize;
                    if !is_function[row][c] {
                        let bit = if bit_idx < all_bits.len() {
                            all_bits[bit_idx]
                        } else {
                            false
                        };
                        bit_idx += 1;

                        // Máscara 0: inverte o bit se (row + col) % 2 == 0
                        let mask = (row + c) % 2 == 0;
                        modules[row][c] = bit ^ mask;
                    }
                }
            }

            col -= 2;
            going_up = !going_up;
        }

        // 5. Aplica a Informação de Formato: Nível M (00) + Máscara 0 (000)
        // Valor pré-calculado com BCH(15, 5) XOR com máscara 0x5412 = 0x5412 (bits: 101010000010010)
        let format_bits: u16 = 0b101010000010010;
        apply_format_info(&mut modules, format_bits);

        Ok(Self { size, modules })
    }

    /// Retorna a matriz bidimensional de módulos booleanos (true = preto, false = branco).
    pub fn to_matrix(&self) -> Vec<Vec<bool>> {
        self.modules.clone()
    }

    /// Converte o QR Code para um documento SVG vetorial escalável e nítido.
    pub fn to_svg(&self, pixel_size: u32, margin: u32) -> String {
        let total_modules = (self.size as u32) + (margin * 2);
        let total_size = total_modules * pixel_size;

        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {0} {0}" width="{0}" height="{0}" shape-rendering="crispEdges">"##,
            total_size
        );
        svg.push_str(r##"<rect width="100%" height="100%" fill="#ffffff"/>"##);
        svg.push_str(r##"<path fill="#000000" d=""##);

        for (r, row) in self.modules.iter().enumerate() {
            for (c, &is_dark) in row.iter().enumerate() {
                if is_dark {
                    let x = (c as u32 + margin) * pixel_size;
                    let y = (r as u32 + margin) * pixel_size;
                    svg.push_str(&format!("M{} {}h{}v{}h-{}z ", x, y, pixel_size, pixel_size, pixel_size));
                }
            }
        }

        svg.push_str(r##""/>"##);
        svg.push_str("</svg>");
        svg
    }

    /// Renderiza uma representação ASCII compacta em console (útil para testes unitários e logs).
    pub fn to_ascii(&self) -> String {
        let mut out = String::new();
        for row in &self.modules {
            for &is_dark in row {
                out.push(if is_dark { '█' } else { ' ' });
            }
            out.push('\n');
        }
        out
    }

    /// Converte a matriz de módulos para um buffer de pixels RGBA8 nítido com margem de respiro.
    pub fn to_rgba8(&self, pixel_scale: u32, margin: u32) -> (u32, u32, Vec<u8>) {
        let scale = pixel_scale.max(1);
        let total_modules = (self.size as u32) + (margin * 2);
        let width = total_modules * scale;
        let height = total_modules * scale;
        let mut buffer = vec![255u8; (width * height * 4) as usize]; // Inicializa branco RGBA

        for (r, row) in self.modules.iter().enumerate() {
            for (c, &is_dark) in row.iter().enumerate() {
                if is_dark {
                    let start_x = (c as u32 + margin) * scale;
                    let start_y = (r as u32 + margin) * scale;
                    for py in 0..scale {
                        for px in 0..scale {
                            let x = start_x + px;
                            let y = start_y + py;
                            let idx = ((y * width + x) * 4) as usize;
                            if idx + 3 < buffer.len() {
                                buffer[idx] = 0;     // R
                                buffer[idx + 1] = 0; // G
                                buffer[idx + 2] = 0; // B
                                buffer[idx + 3] = 255; // A
                            }
                        }
                    }
                }
            }
        }

        (width, height, buffer)
    }
}

// ----------------------------------------------------------------------------
// Funções Auxiliares de Criptografia / Álgebra de Galois GF(2^8) & Reed-Solomon
// ----------------------------------------------------------------------------

fn init_gf256() -> ([u8; 256], [u8; 256]) {
    let mut exp = [0u8; 256];
    let mut log = [0u8; 256];
    let mut val = 1u16;

    for i in 0..255 {
        exp[i] = val as u8;
        log[val as usize] = i as u8;
        val <<= 1;
        if (val & 0x100) != 0 {
            val ^= 0x11D; // Polinômio primitivo x^8 + x^4 + x^3 + x^2 + 1
        }
    }
    exp[255] = exp[0];
    (exp, log)
}

fn gf_mul(a: u8, b: u8, exp: &[u8; 256], log: &[u8; 256]) -> u8 {
    if a == 0 || b == 0 {
        0
    } else {
        let idx = (log[a as usize] as usize + log[b as usize] as usize) % 255;
        exp[idx]
    }
}

fn generate_ec_polynomial(k: usize, exp: &[u8; 256], log: &[u8; 256]) -> Vec<u8> {
    let mut poly = vec![1u8];
    for i in 0..k {
        let alpha_i = exp[i % 255];
        let mut next = vec![0u8; poly.len() + 1];
        for (j, &c) in poly.iter().enumerate() {
            next[j] ^= c;
            next[j + 1] ^= gf_mul(c, alpha_i, exp, log);
        }
        poly = next;
    }
    poly
}

fn compute_error_correction(
    data: &[u8],
    ec_count: usize,
    exp: &[u8; 256],
    log: &[u8; 256],
) -> Vec<u8> {
    let gen = generate_ec_polynomial(ec_count, exp, log);
    let mut remainder = vec![0u8; ec_count];

    for &byte in data {
        let lead = byte ^ remainder[0];
        for i in 0..ec_count - 1 {
            remainder[i] = remainder[i + 1] ^ gf_mul(lead, gen[i + 1], exp, log);
        }
        remainder[ec_count - 1] = gf_mul(lead, gen[ec_count], exp, log);
    }
    remainder
}

fn push_bits(vec: &mut Vec<bool>, val: u32, len: usize) {
    for i in (0..len).rev() {
        vec.push(((val >> i) & 1) == 1);
    }
}

// ----------------------------------------------------------------------------
// Funções Auxiliares de Padrões e Layout de Módulos (ISO/IEC 18004)
// ----------------------------------------------------------------------------

fn place_finder(
    modules: &mut Vec<Vec<bool>>,
    is_function: &mut Vec<Vec<bool>>,
    start_r: usize,
    start_c: usize,
) {
    for r in 0..7 {
        for c in 0..7 {
            let row = start_r + r;
            let col = start_c + c;
            let is_black = r == 0 || r == 6 || c == 0 || c == 6 || (r >= 2 && r <= 4 && c >= 2 && c <= 4);
            modules[row][col] = is_black;
            is_function[row][col] = true;
        }
    }
}

fn place_separators(modules: &mut Vec<Vec<bool>>, is_function: &mut Vec<Vec<bool>>) {
    // Ao redor do Finder superior-esquerdo
    for i in 0..8 {
        modules[7][i] = false;
        is_function[7][i] = true;
        modules[i][7] = false;
        is_function[i][7] = true;
    }
    // Ao redor do Finder superior-direito
    for i in 0..8 {
        modules[7][13 + i] = false;
        is_function[7][13 + i] = true;
        modules[i][13] = false;
        is_function[i][13] = true;
    }
    // Ao redor do Finder inferior-esquerdo
    for i in 0..8 {
        modules[13][i] = false;
        is_function[13][i] = true;
        modules[13 + i][7] = false;
        is_function[13 + i][7] = true;
    }
}

fn reserve_format_info(is_function: &mut Vec<Vec<bool>>) {
    // Ao redor do Finder superior-esquerdo
    for i in 0..9 {
        is_function[8][i] = true;
        is_function[i][8] = true;
    }
    // Abaixo do Finder superior-direito
    for i in 13..21 {
        is_function[8][i] = true;
    }
    // À direita do Finder inferior-esquerdo
    for i in 13..21 {
        is_function[i][8] = true;
    }
}

fn apply_format_info(modules: &mut Vec<Vec<bool>>, format_bits: u16) {
    // Posiciona os 15 bits nas posições reservadas de formato
    let bit = |idx: usize| -> bool { ((format_bits >> idx) & 1) == 1 };

    // Ao redor do Finder superior-esquerdo (bits 0 a 14)
    modules[8][0] = bit(0);
    modules[8][1] = bit(1);
    modules[8][2] = bit(2);
    modules[8][3] = bit(3);
    modules[8][4] = bit(4);
    modules[8][5] = bit(5);
    modules[8][7] = bit(6);
    modules[8][8] = bit(7);
    modules[7][8] = bit(8);
    modules[5][8] = bit(9);
    modules[4][8] = bit(10);
    modules[3][8] = bit(11);
    modules[2][8] = bit(12);
    modules[1][8] = bit(13);
    modules[0][8] = bit(14);

    // Segundo conjunto dividido entre superior-direito e inferior-esquerdo
    // Superior-direito (bits 0 a 7 da direita para esquerda)
    for i in 0..8 {
        modules[8][20 - i] = bit(i);
    }
    // Inferior-esquerdo (bits 8 a 14 de baixo para cima)
    for i in 0..7 {
        modules[20 - i][8] = bit(8 + i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_pairing_code_creates_valid_21x21_qr() {
        let code = "GNO-7X9B-2M4K";
        let qr = QrCode::encode_text(code).expect("QR code deve codificar código de 13 caracteres");
        assert_eq!(qr.size, 21);
        assert_eq!(qr.modules.len(), 21);
        assert_eq!(qr.modules[0].len(), 21);

        // Os três cantos devem ter os Finder Patterns (topo-esquerda, topo-direita, base-esquerda)
        // Centro do finder (row 3, col 3) deve ser preto
        assert!(qr.modules[3][3]);
        assert!(qr.modules[3][17]);
        assert!(qr.modules[17][3]);

        // Separadores devem ser brancos (ex: row 7, col 0)
        assert!(!qr.modules[7][0]);
    }

    #[test]
    fn test_qr_to_svg_generation() {
        let code = "GNO-TEST-1234";
        let qr = QrCode::encode_text(code).expect("QR válido");
        let svg = qr.to_svg(8, 2);

        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("viewBox=\"0 0 200 200\"")); // (21 + 4) * 8 = 200
        assert!(svg.contains("<path fill=\"#000000\""));
    }

    #[test]
    fn test_qr_to_rgba8_buffer() {
        let code = "GNO-1111-2222";
        let qr = QrCode::encode_text(code).expect("QR válido");
        let (w, h, buffer) = qr.to_rgba8(4, 1);

        assert_eq!(w, (21 + 2) * 4);
        assert_eq!(h, (21 + 2) * 4);
        assert_eq!(buffer.len(), (w * h * 4) as usize);
    }

    #[test]
    fn test_text_too_long_returns_graceful_error() {
        let long_text = "GNO-VERY-LONG-STRING-THAT-EXCEEDS-CAPACITY-123456789";
        let res = QrCode::encode_text(long_text);
        assert!(res.is_err());
    }
}

