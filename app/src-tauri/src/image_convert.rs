use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{anyhow, Result};
use image::codecs::avif::AvifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat as ImgFormat, RgbImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetFormat {
    Jpg,
    Png,
    Webp,
    Tiff,
    Avif,
    Bmp,
    Pdf,
}

impl TargetFormat {
    fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "jpg" | "jpeg" => Ok(TargetFormat::Jpg),
            "png" => Ok(TargetFormat::Png),
            "webp" => Ok(TargetFormat::Webp),
            "tiff" | "tif" => Ok(TargetFormat::Tiff),
            "avif" => Ok(TargetFormat::Avif),
            "bmp" => Ok(TargetFormat::Bmp),
            "pdf" => Ok(TargetFormat::Pdf),
            other => Err(anyhow!("Formato de destino não suportado: {other}")),
        }
    }

    fn extension(&self) -> &'static str {
        match self {
            TargetFormat::Jpg => "jpg",
            TargetFormat::Png => "png",
            TargetFormat::Webp => "webp",
            TargetFormat::Tiff => "tiff",
            TargetFormat::Avif => "avif",
            TargetFormat::Bmp => "bmp",
            TargetFormat::Pdf => "pdf",
        }
    }

    fn image_format(&self) -> Option<ImgFormat> {
        match self {
            TargetFormat::Jpg => Some(ImgFormat::Jpeg),
            TargetFormat::Png => Some(ImgFormat::Png),
            TargetFormat::Webp => Some(ImgFormat::WebP),
            TargetFormat::Tiff => Some(ImgFormat::Tiff),
            TargetFormat::Avif => Some(ImgFormat::Avif),
            TargetFormat::Bmp => Some(ImgFormat::Bmp),
            TargetFormat::Pdf => None,
        }
    }
}

/// Qualidade JPEG usada tanto no .jpg de saída quanto na imagem embutida
/// no PDF. 90 é visualmente indistinguível do original para fotos e
/// documentos escaneados, com arquivo bem menor que 95-100.
const JPEG_QUALITY: u8 = 90;

/// Velocidade do codificador AVIF (1 = mais lento/menor, 10 = mais rápido).
/// Medido numa foto de 12 MP, em release, 12 núcleos, com a feature
/// `rayon` do `image` ligada (sem ela o AVIF roda em um núcleo só):
/// padrão do `image` = 79 s (sem rayon), 8 = 8,9 s, 9 = 5,0 s com o mesmo
/// tamanho de arquivo, 10 = 2,1 s mas arquivo 60% maior.
const AVIF_SPEED: u8 = 9;
const AVIF_QUALITY: u8 = 80;

/// Carrega a imagem de origem. SVG é rasterizado; HEIC e AVIF ainda não
/// são suportados como origem (os dois dependem de codec nativo que o app
/// não embute).
pub(crate) fn load_source_image(input_path: &Path) -> Result<DynamicImage> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "svg" {
        return load_svg_as_image(input_path);
    }

    if ext == "heic" || ext == "heif" {
        return Err(anyhow!(
            "Conversão de HEIC ainda não implementada nesta versão. Será adicionada em uma atualização futura."
        ));
    }

    if ext == "avif" {
        return Err(anyhow!(
            "AVIF ainda não pode ser usado como origem nesta versão (só como destino)."
        ));
    }

    // Limites explícitos de decodificação: sem isso, um arquivo de imagem
    // malformado/malicioso com dimensões absurdas declaradas no cabeçalho
    // pode fazer o decodificador tentar alocar memória suficiente para
    // travar o processo antes mesmo de validar os dados reais (um "clássico"
    // vetor de negação de serviço em decodificadores de imagem). Os limites
    // abaixo cobrem com folga qualquer foto ou scan legítimo.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(512 * 1024 * 1024);

    let mut reader = image::ImageReader::open(input_path)
        .map_err(|e| anyhow!("Falha ao abrir a imagem de origem: {e}"))?;
    reader.limits(limits.clone());
    let mut decoder = reader
        .with_guessed_format()
        .map_err(|e| anyhow!("Falha ao identificar o formato da imagem: {e}"))?
        .into_decoder()
        .map_err(|e| anyhow!("Falha ao decodificar a imagem de origem: {e}"))?;

    // Mesma checagem que `ImageReader::decode` faz: recusa antes de alocar
    // se o tamanho total declarado passa do limite.
    limits
        .reserve(decoder.total_bytes())
        .map_err(|e| anyhow!("Imagem grande demais para converter: {e}"))?;

    // Fotos de celular costumam ser gravadas "deitadas", com a rotação
    // correta só anotada no EXIF. Sem aplicar essa anotação, a imagem
    // convertida sai de lado.
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| anyhow!("Falha ao decodificar a imagem de origem: {e}"))?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    Ok(img)
}

fn load_svg_as_image(input_path: &Path) -> Result<DynamicImage> {
    let svg_data =
        std::fs::read(input_path).map_err(|e| anyhow!("Falha ao ler o arquivo SVG: {e}"))?;

    // Sem carregar as fontes do sistema, o resvg simplesmente omite todo
    // texto do SVG (sem erro nenhum).
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    opt.font_family = "Arial".to_owned();

    let tree = resvg::usvg::Tree::from_data(&svg_data, &opt)
        .map_err(|e| anyhow!("Falha ao interpretar SVG: {e}"))?;

    let size = tree.size();
    let width = size.width().ceil().max(1.0) as u32;
    let height = size.height().ceil().max(1.0) as u32;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| anyhow!("Dimensões de SVG inválidas"))?;

    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::default(),
        &mut pixmap.as_mut(),
    );

    // O tiny-skia guarda os pixels com alfa pré-multiplicado; o `image`
    // espera alfa direto. Sem desfazer, bordas semitransparentes escurecem.
    let rgba: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    let buffer = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| anyhow!("Falha ao converter pixels do SVG renderizado"))?;

    Ok(DynamicImage::ImageRgba8(buffer))
}

/// Achata a transparência sobre fundo branco. Formatos sem canal alfa
/// (JPG, PDF via JPEG) descartariam o alfa e deixariam as áreas
/// transparentes com a cor que estiver "por baixo" (quase sempre preto).
fn flatten_on_white(img: &DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let a = a as u16;
        let blend = |c: u8| ((c as u16 * a + 255 * (255 - a) + 127) / 255) as u8;
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

fn encode_jpeg(rgb: &RgbImage) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY)
        .encode_image(rgb)
        .map_err(|e| anyhow!("Falha ao gerar JPEG: {e}"))?;
    Ok(bytes)
}

/// Página A4 (mm) e margem usadas no PDF.
const A4_SHORT_MM: f32 = 210.0;
const A4_LONG_MM: f32 = 297.0;
const PAGE_MARGIN_MM: f32 = 10.0;
/// Resolução de referência para imagens pequenas: elas entram no PDF no
/// tamanho "natural" de tela, sem serem esticadas até a margem.
const NATURAL_DPI: f32 = 96.0;

/// Gera um PDF de uma página A4 (retrato ou paisagem, conforme a
/// proporção da imagem) com a imagem centralizada. Imagens grandes são
/// reduzidas para caber nas margens; pequenas ficam no tamanho natural.
/// A imagem vai embutida como JPEG: sem isso, uma foto de 4 MB virava um
/// PDF de 32 MB (pixels crus).
fn save_as_pdf(img: &DynamicImage, output_path: &Path) -> Result<()> {
    use printpdf::{
        ColorBits, ColorSpace, Image, ImageFilter, ImageTransform, ImageXObject, Mm, PdfDocument,
        Px,
    };

    let rgb = flatten_on_white(img);
    let (px_w, px_h) = (rgb.width(), rgb.height());

    let (page_w, page_h) = if px_w > px_h {
        (A4_LONG_MM, A4_SHORT_MM)
    } else {
        (A4_SHORT_MM, A4_LONG_MM)
    };
    let natural_w = px_w as f32 / NATURAL_DPI * 25.4;
    let natural_h = px_h as f32 / NATURAL_DPI * 25.4;
    let scale = ((page_w - 2.0 * PAGE_MARGIN_MM) / natural_w)
        .min((page_h - 2.0 * PAGE_MARGIN_MM) / natural_h)
        .min(1.0);
    let (draw_w, draw_h) = (natural_w * scale, natural_h * scale);
    let dpi = NATURAL_DPI / scale;

    let (doc, page1, layer1) = PdfDocument::new("arquivoX - Imagem", Mm(page_w), Mm(page_h), "Camada 1");
    let layer = doc.get_page(page1).get_layer(layer1);

    let image_xobject = ImageXObject {
        width: Px(px_w as usize),
        height: Px(px_h as usize),
        color_space: ColorSpace::Rgb,
        bits_per_component: ColorBits::Bit8,
        interpolate: true,
        image_data: encode_jpeg(&rgb)?,
        image_filter: Some(ImageFilter::DCT),
        clipping_bbox: None,
    };

    let pdf_image: Image = image_xobject.into();
    pdf_image.add_to_layer(
        layer,
        ImageTransform {
            translate_x: Some(Mm((page_w - draw_w) / 2.0)),
            translate_y: Some(Mm((page_h - draw_h) / 2.0)),
            dpi: Some(dpi),
            ..Default::default()
        },
    );

    doc.save(&mut BufWriter::new(
        File::create(output_path).map_err(|e| anyhow!("Falha ao criar PDF: {e}"))?,
    ))
    .map_err(|e| anyhow!("Falha ao salvar PDF: {e}"))?;

    Ok(())
}

/// Converte um arquivo de imagem para o formato de destino.
/// Retorna o caminho completo do arquivo de saída.
pub fn convert_image(input_path: &str, output_dir: &str, target: &str) -> Result<String> {
    let input = Path::new(input_path);
    if !input.exists() {
        return Err(anyhow!("Arquivo de origem não encontrado: {input_path}"));
    }

    let target_format = TargetFormat::from_str(target)?;
    let img = load_source_image(input)?;

    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo_convertido");

    let ext = target_format.extension();
    let output_path = Path::new(output_dir).join(format!("{stem}-{ext}.{ext}"));

    match target_format {
        TargetFormat::Pdf => save_as_pdf(&img, &output_path)?,
        TargetFormat::Jpg => {
            std::fs::write(&output_path, encode_jpeg(&flatten_on_white(&img))?)
                .map_err(|e| anyhow!("Falha ao salvar imagem convertida: {e}"))?;
        }
        TargetFormat::Avif => {
            let file = File::create(&output_path)
                .map_err(|e| anyhow!("Falha ao salvar imagem convertida: {e}"))?;
            // O codificador AVIF só aceita 8 bits por canal.
            let img = if img.color().has_alpha() {
                DynamicImage::ImageRgba8(img.to_rgba8())
            } else {
                DynamicImage::ImageRgb8(img.to_rgb8())
            };
            img.write_with_encoder(AvifEncoder::new_with_speed_quality(
                BufWriter::new(file),
                AVIF_SPEED,
                AVIF_QUALITY,
            ))
            .map_err(|e| anyhow!("Falha ao salvar imagem convertida: {e}"))?;
        }
        _ => {
            let fmt = target_format
                .image_format()
                .ok_or_else(|| anyhow!("Formato de destino inválido"))?;
            img.save_with_format(&output_path, fmt)
                .map_err(|e| anyhow!("Falha ao salvar imagem convertida: {e}"))?;
        }
    }

    Ok(output_path.to_string_lossy().to_string())
}

pub fn supported_target_formats() -> Vec<&'static str> {
    vec!["jpg", "png", "webp", "tiff", "avif", "bmp", "pdf"]
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    // Cada teste usa sua própria subpasta — os testes rodam em paralelo por
    // padrão, e uma pasta fixa compartilhada entre eles causa corrida real
    // (ex: um teste lendo "origem.png" no meio da escrita de outro,
    // resultando em "unexpected end of file"). Mesmo ajuste já aplicado
    // em archive.rs por esse motivo.
    fn make_test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("arquivox_image_test_{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_test_png(dir: &Path) -> std::path::PathBuf {
        let mut img = RgbImage::new(64, 64);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgb([x as u8 * 4, y as u8 * 4, 128]);
        }
        let path = dir.join("origem.png");
        img.save(&path).unwrap();
        path
    }

    /// PNG 40x20 totalmente transparente à esquerda e vermelho opaco à
    /// direita.
    fn make_transparent_png(dir: &Path) -> std::path::PathBuf {
        let img = RgbaImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                Rgba([0, 0, 0, 0])
            } else {
                Rgba([255, 0, 0, 255])
            }
        });
        let path = dir.join("transparente.png");
        img.save(&path).unwrap();
        path
    }

    /// JPEG 40x20 com a tag EXIF de orientação = 6 ("girar 90° no sentido
    /// horário"), como uma foto de celular tirada em pé.
    fn make_rotated_jpeg(dir: &Path) -> std::path::PathBuf {
        let mut plain = Vec::new();
        JpegEncoder::new_with_quality(&mut plain, 90)
            .encode_image(&RgbImage::from_pixel(40, 20, Rgb([0, 128, 0])))
            .unwrap();

        // Segmento APP1/Exif mínimo: cabeçalho TIFF little-endian com uma
        // única entrada IFD (0x0112 Orientation, SHORT, valor 6).
        let tiff: Vec<u8> = [
            &b"II*\0"[..],
            &8u32.to_le_bytes(),
            &1u16.to_le_bytes(),
            &0x0112u16.to_le_bytes(),
            &3u16.to_le_bytes(),
            &1u32.to_le_bytes(),
            &6u16.to_le_bytes(),
            &[0, 0],
            &0u32.to_le_bytes(),
        ]
        .concat();
        let payload = [&b"Exif\0\0"[..], &tiff].concat();
        let seg_len = (payload.len() + 2) as u16;

        let mut jpeg = plain[..2].to_vec(); // SOI
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&seg_len.to_be_bytes());
        jpeg.extend_from_slice(&payload);
        jpeg.extend_from_slice(&plain[2..]);

        let path = dir.join("foto_em_pe.jpg");
        std::fs::write(&path, jpeg).unwrap();
        path
    }

    #[test]
    fn converte_png_para_todos_os_formatos_de_imagem() {
        let dir = make_test_dir("todos_formatos");
        let src = make_test_png(&dir);

        for fmt in ["jpg", "webp", "tiff", "avif", "bmp"] {
            let out = convert_image(src.to_str().unwrap(), dir.to_str().unwrap(), fmt)
                .unwrap_or_else(|e| panic!("falhou convertendo para {fmt}: {e}"));
            assert!(Path::new(&out).exists(), "arquivo de saída não existe: {out}");
            let metadata = std::fs::metadata(&out).unwrap();
            assert!(metadata.len() > 0, "arquivo de saída vazio: {out}");
        }
    }

    #[test]
    fn converte_png_para_pdf() {
        let dir = make_test_dir("pdf");
        let src = make_test_png(&dir);

        let out = convert_image(src.to_str().unwrap(), dir.to_str().unwrap(), "pdf").unwrap();
        assert!(Path::new(&out).exists());
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF"), "arquivo não parece ser um PDF válido");
    }

    #[test]
    fn pdf_de_imagem_embute_jpeg_em_vez_de_pixels_crus() {
        let dir = make_test_dir("pdf_tamanho");
        // 1000x1000 com ruído: crua, ocuparia 3 MB no PDF.
        let img = RgbImage::from_fn(1000, 1000, |x, y| {
            let n = ((x * 7919 + y * 104729) % 251) as u8;
            Rgb([n, (x / 4) as u8, (y / 4) as u8])
        });
        let src = dir.join("grande.png");
        img.save(&src).unwrap();

        let out = convert_image(src.to_str().unwrap(), dir.to_str().unwrap(), "pdf").unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert!(
            bytes.windows(9).any(|w| w == b"DCTDecode"),
            "imagem não foi embutida como JPEG"
        );
        assert!(bytes.len() < 1_500_000, "PDF grande demais: {} bytes", bytes.len());
    }

    #[test]
    fn transparencia_vira_branco_em_jpg() {
        let dir = make_test_dir("transparencia");
        let src = make_transparent_png(&dir);

        let out = convert_image(src.to_str().unwrap(), dir.to_str().unwrap(), "jpg").unwrap();
        let rgb = image::open(&out).unwrap().to_rgb8();
        let left = rgb.get_pixel(5, 10).0;
        let right = rgb.get_pixel(35, 10).0;
        assert!(left.iter().all(|&c| c > 240), "área transparente deveria ficar branca: {left:?}");
        assert!(right[0] > 200 && right[1] < 60, "área opaca deveria continuar vermelha: {right:?}");
    }

    #[test]
    fn aplica_rotacao_exif_de_foto_de_celular() {
        let dir = make_test_dir("exif");
        let src = make_rotated_jpeg(&dir);

        let out = convert_image(src.to_str().unwrap(), dir.to_str().unwrap(), "png").unwrap();
        let decoded = image::open(&out).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (20, 40),
            "a foto deveria ter sido girada para ficar em pé"
        );
    }

    #[test]
    fn svg_com_texto_renderiza_o_texto() {
        let dir = make_test_dir("svg_texto");
        let with_text = dir.join("com_texto.svg");
        let without_text = dir.join("sem_texto.svg");
        let svg = |text: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><rect width="200" height="60" fill="white"/>{text}</svg>"#
            )
        };
        std::fs::write(
            &with_text,
            svg(r#"<text x="10" y="40" font-family="sans-serif" font-size="30" fill="black">Texto</text>"#),
        )
        .unwrap();
        std::fs::write(&without_text, svg("")).unwrap();

        let dark_pixels = |p: &Path| {
            let out = convert_image(p.to_str().unwrap(), dir.to_str().unwrap(), "png").unwrap();
            image::open(out)
                .unwrap()
                .to_rgb8()
                .pixels()
                .filter(|px| px.0[0] < 128)
                .count()
        };
        assert_eq!(dark_pixels(&without_text), 0);
        assert!(dark_pixels(&with_text) > 50, "o texto do SVG não foi desenhado");
    }

    #[test]
    fn converte_svg_para_png() {
        let dir = make_test_dir("svg");
        let svg_path = dir.join("origem.svg");
        std::fs::write(
            &svg_path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="purple"/></svg>"#,
        )
        .unwrap();

        let out = convert_image(svg_path.to_str().unwrap(), dir.to_str().unwrap(), "png").unwrap();
        assert!(Path::new(&out).exists());
        let decoded = image::open(&out).unwrap();
        assert_eq!(decoded.width(), 100);
        assert_eq!(decoded.height(), 100);
    }

    #[test]
    fn rejeita_heic_com_mensagem_clara() {
        let dir = make_test_dir("heic");
        let heic_path = dir.join("origem.heic");
        std::fs::write(&heic_path, b"dummy").unwrap();

        let err = convert_image(heic_path.to_str().unwrap(), dir.to_str().unwrap(), "png")
            .unwrap_err();
        assert!(err.to_string().contains("HEIC"));
    }

    #[test]
    fn rejeita_avif_como_origem_com_mensagem_clara() {
        let dir = make_test_dir("avif_origem");
        let avif_path = dir.join("origem.avif");
        std::fs::write(&avif_path, b"dummy").unwrap();

        let err = convert_image(avif_path.to_str().unwrap(), dir.to_str().unwrap(), "png")
            .unwrap_err();
        assert!(err.to_string().contains("AVIF"));
    }
}
