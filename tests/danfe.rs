use fiscaldoc::canvas::{Document, Item};
use fiscaldoc::documents::{open, parse};
use fiscaldoc::geometry::Rect;
use fiscaldoc::text::Fonts;
use std::path::PathBuf;
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

fn sample(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)
}

fn page_text(page: &[Item]) -> String {
    let texts = page.iter().filter_map(|item| match item {
        Item::Text { content, .. } => Some(content.as_str()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("\n").replace('\u{a0}', " ")
}

fn document_text(document: &Document) -> String {
    document.pages.iter().map(|page| page_text(page)).collect::<Vec<_>>().join("\n")
}

fn text_of(name: &str) -> String {
    document_text(&open(&sample(name), &Fonts::new().unwrap()).unwrap())
}

fn edited(edit: impl FnOnce(String) -> String) -> Document {
    edited_sample("nfe-ibs-cbs-is.xml", edit)
}

fn edited_sample(name: &str, edit: impl FnOnce(String) -> String) -> Document {
    let xml = std::fs::read_to_string(sample(name)).unwrap();
    parse(&edit(xml), &Fonts::new().unwrap()).unwrap()
}

fn assert_contains(text: &str, expected: &[&str]) {
    for value in expected {
        assert!(text.contains(value), "ausente: {value}");
    }
}

fn with_item(ibs_cbs: &str, others: &str) -> String {
    let document = edited(|xml| {
        let start = xml.find("<IBSCBS>").unwrap();
        let end = xml.find("</IBSCBS>").unwrap() + "</IBSCBS>".len();
        format!("{}{others}<IBSCBS>{ibs_cbs}</IBSCBS>{}", &xml[..start], &xml[end..])
    });
    document_text(&document)
}

fn barcodes(page: &[Item]) -> Vec<(Rect, u32)> {
    page.iter()
        .filter_map(|item| match item {
            Item::Barcode { area, widths } => Some((*area, widths.iter().map(|width| u32::from(*width)).sum())),
            _ => None,
        })
        .collect()
}

#[test]
fn prints_the_essential_content() {
    let text = text_of("nfe-ibs-cbs-is.xml");
    assert_contains(
        &text,
        &[
            "RECEBEMOS DE ATACADISTA PONTO CARDEAL LTDA ME",
            "Nº 000.294.141",
            "FOLHA 01/01",
            "4326 0911 2223 3300 0181 5500 1000 2941 4118 5718 1085",
            "999999999999990 - 16/09/2026 13:51:09",
            "3 - REGIME NORMAL",
            "12.222.333/0001-44",
            "001  14/10/2026  1.358,43",
            "003  28/10/2026  1.358,85",
            "0 - Remetente",
            "SACO(30)",
            "RESERVADO AO FISCO",
        ],
    );
}

#[test]
fn blocks_follow_the_official_order() {
    let text = text_of("nfe-ibs-cbs-is.xml");
    let blocks = [
        "CHAVE DE ACESSO",
        "NATUREZA DA OPERAÇÃO",
        "INSCRIÇÃO ESTADUAL DO SUBSTITUTO TRIBUTÁRIO",
        "CÓDIGO DO REGIME TRIBUTÁRIO",
        "TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS",
        "DESTINATÁRIO / REMETENTE",
        "FATURA / DUPLICATAS",
        "TOTAL DOS PRODUTOS E TOTAL DA NOTA",
        "TOTAL DO ICMS / IPI",
        "TOTAL DO IBS / CBS / IS",
        "CÁLCULO DO ISSQN",
        "TRANSPORTADOR / VOLUMES TRANSPORTADOS",
        "DADOS DOS PRODUTOS / SERVIÇOS",
        "DADOS ADICIONAIS",
    ];
    let document = edited(|xml| xml.replace("</ISTot>", "</ISTot><ISSQNtot><vServ>9.00</vServ></ISSQNtot>"));
    let top_of = |title: &str| {
        let mut items =
            document.pages.iter().enumerate().flat_map(|(page, items)| items.iter().map(move |i| (page, i)));
        items
            .find_map(|(page, item)| match item {
                Item::Text { y, content, .. } if content == title => Some((page, *y)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("ausente: {title}"))
    };
    assert!(blocks.windows(2).all(|pair| top_of(pair[0]) <= top_of(pair[1])));
    assert!(!text.contains("CÁLCULO DO ISSQN"));
}

#[test]
fn optional_blocks_follow_the_xml() {
    let text = text_of("nfe-issqn.xml");
    assert_contains(&text, &["CÁLCULO DO ISSQN", "75,00", "CSOSN 0400", "CFOP 6102", "[NCM 32091010]"]);
    for absent in ["TOTAL DO IBS / CBS / IS", "FATURA / DUPLICATAS", "VALOR DO FCP", "MONOFÁSICO", "IBS UF"] {
        assert!(!text.contains(absent), "indevido: {absent}");
    }
    let extras = edited(|xml| {
        xml.replace("<vFCP>0.00", "<vFCP>12.34").replace(
            "</gCBS></IBSCBSTot>",
            "</gCBS><gMono><vIBSMono>5265.50</vIBSMono><vCBSMono>0.00</vCBSMono></gMono></IBSCBSTot>",
        )
    });
    let extras = document_text(&extras);
    assert_contains(&extras, &["VALOR DO FCP", "12,34", "VALOR DO IBS MONOFÁSICO", "5.265,50"]);
    assert!(!extras.contains("VALOR DA CBS MONOFÁSICA"));
}

#[test]
fn grand_total_comes_from_the_reform_total_when_present() {
    let total_of = |document: Document| {
        let text = document_text(&document);
        text.split_once("VALOR TOTAL DA NOTA\n").unwrap().1.lines().next().unwrap().to_owned()
    };
    assert_eq!(total_of(edited(|xml| xml)), "4.350,43");
    assert_eq!(total_of(edited(|xml| xml.replace("<vNFTot>4350.43</vNFTot>", ""))), "4.075,71");
}

#[test]
fn items_stack_only_their_own_taxes() {
    let text = text_of("nfe-ibs-cbs-is.xml");
    assert_contains(
        &text,
        &[
            "805000007",
            "[NCM 40139000] [cClassTrib 000001]",
            "CST 200",
            "20,4654166667",
            "ICMS 2.455,85\nIBS/CBS 2.357,62",
            "ICMS 4,00%\nIBS UF 0,10%\nIBS MUN 0,00%\nCBS 0,90%",
            "ICMS 98,23\nIBS UF 2,36\nIBS MUN 0,00\nCBS 21,22",
        ],
    );
    assert!(!text.contains("IPI 0,00") && !text.contains("TRIBUTÁVEL"));

    let taxable = edited(|xml| xml.replacen("<vUnTrib>20.4654166667", "<vUnTrib>1.2345", 1));
    assert_contains(&document_text(&taxable).replace('\n', " "), &["[VLR UNIT TRIBUTÁVEL 1,2345/UN]"]);
}

#[test]
fn reduced_rates_print_the_effective_rate() {
    let text = with_item(
        "<gIBSCBS><vBC>100.00</vBC>\
         <gIBSUF><pIBSUF>0.1000</pIBSUF><gRed><pAliqEfet>0.0425</pAliqEfet></gRed><vIBSUF>0.04</vIBSUF></gIBSUF>\
         <gCBS><pCBS>0.7000</pCBS><gRed><pAliqEfet>0.3600</pAliqEfet></gRed><vCBS>0.36</vCBS></gCBS></gIBSCBS>",
        "",
    );
    assert_contains(&text, &["IBS UF 0,0425%", "CBS 0,36%"]);
    assert!(!text.contains("CBS 0,70%"));
}

#[test]
fn single_phase_items_accept_both_shapes() {
    let flat = with_item(
        "<gIBSCBSMono><gMonoPadrao><qBCMono>350.0000</qBCMono><adRemIBS>0.1500</adRemIBS><adRemCBS>0.2512</adRemCBS>\
         <vIBSMono>52.50</vIBSMono><vCBSMono>87.92</vCBSMono></gMonoPadrao></gIBSCBSMono>",
        "",
    );
    assert_contains(&flat, &["IBS MONO 350 UN", "IBS MONO 0,15/UN", "IBS MONO 52,50", "CBS MONO 0,2512/UN"]);

    let split = with_item(
        "<gIBSCBSMono><gIBSMonoAdValorem><gMonoPadrao><vBCMono>1000.00</vBCMono>\
         <pAliqMonoUF>1.5000</pAliqMonoUF><vIBSMonoUF>15.00</vIBSMonoUF>\
         <pAliqMonoMun>0.0500</pAliqMonoMun><vIBSMonoMun>0.50</vIBSMonoMun><vIBSMono>15.50</vIBSMono>\
         </gMonoPadrao></gIBSMonoAdValorem><gCBSMonoAdRem><gMonoPadrao><qBCMono>777.5000</qBCMono>\
         <adRemCBS>0.3000</adRemCBS><vCBSMono>233.25</vCBSMono></gMonoPadrao></gCBSMonoAdRem></gIBSCBSMono>",
        "",
    );
    assert_contains(
        &split,
        &["IBS UF MONO\n1.000,00", "IBS UF MONO\n1,50%", "IBS MUN MONO\n0,05%", "CBS MONO 777,5 UN", "CBS MONO 233,25"],
    );
}

#[test]
fn selective_tax_separates_percentage_from_specific_rate() {
    let fields = "<vBCIS>500.00</vBCIS><pIS>10.0000</pIS><adRemIS>0.5000</adRemIS>\
                  <gRed><pAliqEfetIS>8.0000</pAliqEfetIS></gRed><uTrib>LT</uTrib><qTrib>50.0000</qTrib><vIS>65.00</vIS>";
    for tax in [format!("<IS>{fields}</IS>"), format!("<IS><gIS>{fields}</gIS></IS>")] {
        let text = with_item("", &tax);
        assert_contains(&text, &["IS 500,00", "IS 50 LT", "IS 10,00%", "IS EFETIVA 8,00%", "IS 0,50/LT"]);
        assert_eq!(text.matches("IS 65,00").count(), 1);
    }
}

#[test]
fn missing_protocol_is_announced() {
    let text = text_of("nfe-sem-protocolo.xml");
    assert_contains(&text, &["PROTOCOLO DE AUTORIZAÇÃO DE USO", "SEM PROTOCOLO DE AUTORIZAÇÃO"]);
    assert!(!text.contains("999999999999990 -"));
}

#[test]
fn special_issuance_carries_its_wording() {
    assert_contains(&text_of("nfe-homologacao.xml"), &["SEM VALOR FISCAL"]);
    assert!(!text_of("nfe-issqn.xml").contains("SEM VALOR FISCAL"));
    assert_contains(
        &text_of("nfe-contingencia-svcan.xml"),
        &["Início da contingência: 12/03/2026 08:15:00", "ou no site da Sefaz Autorizadora"],
    );
    let epec = std::fs::read_to_string(sample("nfe-contingencia-epec.xml")).unwrap();
    let wording = "EPEC REGULARMENTE RECEBIDO PELA SECRETARIA DA RECEITA FEDERAL DO BRASIL";
    let fonts = Fonts::new().unwrap();
    let authorized = document_text(&parse(&epec, &fonts).unwrap());
    assert_contains(&authorized, &[wording, "PROTOCOLO DE AUTORIZAÇÃO DE USO"]);
    let pending = document_text(&parse(&epec.replace("protNFe", "outro"), &fonts).unwrap());
    assert_contains(
        &pending,
        &[wording, "PROTOCOLO DE AUTORIZAÇÃO DO EPEC\nNÃO CONSTA NO XML – INFORMAR O PROTOCOLO DO EPEC"],
    );
    assert!(!authorized.contains("NÃO CONSTA NO XML"));
    assert!(!pending.contains("SEM PROTOCOLO"));
}

#[test]
fn security_paper_carries_the_additional_barcode() {
    let document = open(&sample("nfe-contingencia-fsda.xml"), &Fonts::new().unwrap()).unwrap();
    let text = document_text(&document);
    assert_contains(
        &text,
        &[
            "DANFE EM CONTINGÊNCIA - IMPRESSO EM DECORRÊNCIA DE PROBLEMAS TÉCNICOS",
            "DADOS DA NF-E",
            "3251 2222 3330 0014 4000 0000 0110 0002 2103",
            "Motivo: ",
        ],
    );
    assert!(!text.contains("Consulta de autenticidade") && !text.contains("PROTOCOLO DE AUTORIZAÇÃO DE USO"));
    let modules: Vec<u32> = barcodes(&document.pages[0]).iter().map(|(_, modules)| *modules).collect();
    assert_eq!(modules, [277, 20 * 11 + 13]);
}

fn touches(item: &Item, area: &Rect) -> bool {
    let own = match item {
        Item::Bar(own) => *own,
        Item::Text { x, y, block, .. } => Rect::new(*x, *y, block.width, block.height),
        _ => return false,
    };
    own.x < area.right() && own.right() > area.x && own.y < area.bottom() && own.bottom() > area.y
}

#[test]
fn barcodes_keep_the_minimum_size() {
    for (name, count) in [("nfe-issqn.xml", 1), ("nfe-cnpj-alfanumerico.xml", 1), ("nfe-contingencia-fsda.xml", 2)] {
        let document = open(&sample(name), &Fonts::new().unwrap()).unwrap();
        let codes = barcodes(&document.pages[0]);
        assert_eq!(codes.len(), count, "{name}");
        for (area, modules) in codes {
            let quiet_zone = 10.0 * area.width / modules as f32;
            let clear = Rect::new(area.x - quiet_zone, area.y, area.width + 2.0 * quiet_zone, area.height);
            assert!(!document.pages[0].iter().any(|item| touches(item, &clear)), "{name}: {quiet_zone}");
            assert!(area.width + 2.0 * quiet_zone >= 115.0, "{name}: {}", area.width);
            assert!(area.height >= 8.0);
        }
    }
}

#[test]
fn ordinary_values_are_never_shrunk() {
    let fonts = Fonts::new().unwrap();
    for entry in std::fs::read_dir(sample("")).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().to_string_lossy().starts_with("nfe-") {
            assert_full_size(&open(&path, &fonts).unwrap());
        }
    }
    let precise = edited(|xml| {
        xml.replacen("<vUnCom>20.4654166667", "<vUnCom>12345.6789012345", 1).replacen(
            "<vUnCom>13.4988333333",
            "<vUnCom>123456.7890123456",
            1,
        )
    });
    assert_contains(&document_text(&precise), &["12.345,6789012345", "123.456,7890123456"]);
    assert_full_size(&precise);
}

fn assert_full_size(document: &Document) {
    for item in document.pages.iter().flatten() {
        if let Item::Text { content, block, .. } = item {
            let points = unsafe { IDWriteTextFormat::GetFontSize(&block.layout) } * 72.0 / 96.0;
            let expected = [5.0_f32, 5.5, 6.0, 8.0, 10.0, 12.0];
            assert!(expected.iter().any(|size| (size - points).abs() < 0.01), "{points}: {content}");
        }
    }
}

#[test]
fn long_documents_repeat_the_header_and_close_on_the_last_page() {
    let document = open(&sample("nfe-iso88591.xml"), &Fonts::new().unwrap()).unwrap();
    let pages: Vec<String> = document.pages.iter().map(|page| page_text(page)).collect();
    let total = pages.len();
    assert!(total > 1);
    for (index, page) in pages.iter().enumerate() {
        let folio = format!("FOLHA {:02}/{total:02}", index + 1);
        assert_contains(page, &[&folio, "CHAVE DE ACESSO", "NATUREZA DA OPERAÇÃO", "CNPJ / CPF", "CÓDIGO"]);
        assert_eq!(page.contains("RECEBEMOS DE"), index == 0);
        assert_eq!(page.contains("INFORMAÇÕES COMPLEMENTARES"), index + 1 == total);
    }
    assert_contains(&pages[0], &["168 1006"]);
    assert_contains(&pages[total - 1], &["970 0004"]);
}

#[test]
fn nothing_is_dropped_from_crowded_invoices() {
    let installments: String =
        (100..160).map(|n| format!("<dup><nDup>{n}</nDup><dVenc>2027-01-15</dVenc><vDup>9.90</vDup></dup>")).collect();
    let notes = format!("{}FIM", "Observação do contribuinte. ".repeat(600));
    let document = edited(|xml| {
        xml.replace("</fat>", &format!("</fat>{installments}"))
            .replace("</vol>", "</vol><vol><qVol>3</qVol><esp>CAIXA</esp></vol>")
            .replace("</imposto>", "</imposto><infAdProd>LOTE 77</infAdProd>")
            .replace("<infCpl>", &format!("<infCpl>{notes}"))
    });
    let text = document_text(&document);
    for number in 100..160 {
        assert!(text.contains(&format!("{number}  15/01/2027  9,90")), "duplicata {number}");
    }
    assert_contains(&text, &["SACO(30)", "CAIXA", "LOTE 77", "FIM"]);
    assert_inside_paper(&document);
}

#[test]
fn everything_stays_inside_the_paper() {
    let fonts = Fonts::new().unwrap();
    for entry in std::fs::read_dir(sample("")).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().to_string_lossy().starts_with("nfe-") {
            assert_inside_paper(&open(&path, &fonts).unwrap());
        }
    }
}

fn assert_inside_paper(document: &Document) {
    for item in document.pages.iter().flatten() {
        let (x, y, right, bottom) = match item {
            Item::Bar(area) | Item::Barcode { area, .. } | Item::QrCode { area, .. } => {
                (area.x, area.y, area.right(), area.bottom())
            }
            Item::Text { x, y, block, .. } => (*x, *y, x + block.width, y + block.height),
        };
        assert!(x >= 0.0 && y >= 0.0 && right <= document.paper.width && bottom <= document.paper.height);
    }
}

#[test]
fn fuel_taxed_earlier_shows_its_tax() {
    let document = edited(|xml| {
        let start = xml.find("<ICMS>").unwrap();
        let end = xml.find("</ICMS>").unwrap();
        let retained = "<ICMS61><orig>0</orig><CST>61</CST><qBCMonoRet>1000.0000</qBCMonoRet>\
                        <adRemICMSRet>1.4700</adRemICMSRet><vICMSMonoRet>1470.00</vICMSMonoRet></ICMS61>";
        format!("{}<ICMS>{retained}{}", &xml[..start], &xml[end..])
    });
    assert_contains(&document_text(&document), &["ICMS MONO RET ANT\n1.470,00", "ICMS MONO RET ANT\n1,47/UN"]);
}

#[test]
fn long_values_wrap_at_full_size() {
    let street = "AVENIDA PRESIDENTE JUSCELINO KUBITSCHEK DE OLIVEIRA TORRE NORTE GALPAO DE RECEBIMENTO";
    let document = edited(|xml| {
        let recipient = xml.find("<enderDest>").unwrap();
        let start = recipient + xml[recipient..].find("<xLgr>").unwrap() + "<xLgr>".len();
        let end = start + xml[start..].find("</xLgr>").unwrap();
        format!("{}{street}{}", &xml[..start], &xml[end..])
    });
    let block = document.pages[0].iter().find_map(|item| match item {
        Item::Text { content, block, .. } if content.contains(street) => Some(block),
        _ => None,
    });
    let block = block.unwrap();
    let points = unsafe { IDWriteTextFormat::GetFontSize(&block.layout) } * 72.0 / 96.0;
    assert!((points - 10.0).abs() < 0.01, "{points}");
    assert!(block.height > 8.0);
}

#[test]
fn items_stay_on_the_first_page_when_only_the_notes_overflow() {
    let notes = "Observação complementar da operação. ".repeat(130);
    let document = edited(|xml| xml.replace("<infCpl>", &format!("<infCpl>{notes}")));
    assert!(page_text(&document.pages[0]).contains("COMPONENTE PADRAO"));
    let printed = document_text(&document).matches("complementar da operação").count();
    assert!(printed > 100, "{printed}");
}

#[test]
fn older_layouts_keep_their_dates() {
    let older = |xml: String| {
        xml.replace("<dhEmi>2026-09-16T13:51:03-03:00</dhEmi>", "<dEmi>2014-05-06</dEmi>")
            .replace("<tpNF>", "<dSaiEnt>2014-05-07</dSaiEnt><hSaiEnt>18:19:20</hSaiEnt><tpNF>")
    };
    assert_contains(
        &document_text(&edited(older)),
        &["DATA DE EMISSÃO\n06/05/2014", "DATA DE ENTRADA / SAÍDA\n07/05/2014", "HORA DE SAÍDA\n18:19:20"],
    );
    let contingency = edited_sample("nfe-contingencia-fsda.xml", |xml| {
        let start = xml.find("<dhEmi>").unwrap();
        let end = xml.find("</dhEmi>").unwrap();
        let date = &xml[start + "<dhEmi>".len()..][..10];
        format!("{}<dEmi>{date}</dEmi>{}", &xml[..start], &xml[end + "</dhEmi>".len()..])
    });
    assert_contains(&document_text(&contingency), &["3251 2222 3330 0014 4000 0000 0110 0002 2103"]);
    assert_eq!(barcodes(&contingency.pages[0]).len(), 2);
}

#[test]
fn simples_nacional_shows_its_ibs_and_cbs() {
    let document = edited(|xml| {
        let start = xml.find("<gIBSCBS>").unwrap();
        let end = xml.find("</gIBSCBS>").unwrap() + "</gIBSCBS>".len();
        let group = "<gTribSN><gIBSSN><pIBSSN>1.1100</pIBSSN><vIBSSN>27.27</vIBSSN></gIBSSN>\
                     <gCBSSN><pCBSSN>2.2200</pCBSSN><vCBSSN>54.54</vCBSSN></gCBSSN></gTribSN>";
        let total = "<gTribSN><vIBSSN>127.27</vIBSSN><vCBSSN>154.54</vCBSSN></gTribSN></IBSCBSTot>";
        format!("{}{group}{}", &xml[..start], &xml[end..]).replace("</IBSCBSTot>", total)
    });
    assert_contains(
        &document_text(&document),
        &[
            "IBS SN 1,11%\nCBS SN 2,22%",
            "IBS SN 27,27\nCBS SN 54,54",
            "VALOR DO IBS DO SIMPLES NACIONAL\n127,27",
            "VALOR DA CBS DO SIMPLES NACIONAL\n154,54",
            "VALOR DO IBS UF",
        ],
    );
    assert_full_size(&document);
}

#[test]
fn single_phase_tax_collected_earlier_is_printed() {
    let stated = with_item(
        "<gIBSCBSMono><gIBSMonoAdRem><gMonoRet><vIBSMonoRet>52.50</vIBSMonoRet></gMonoRet></gIBSMonoAdRem>\
         <gCBSMonoAdRem><gMonoRet><vCBSMonoRet>87.92</vCBSMonoRet></gMonoRet></gCBSMonoAdRem></gIBSCBSMono>",
        "",
    );
    assert_contains(&stated, &["IBS MONO RET ANT\n52,50\nCBS MONO RET ANT\n87,92"]);

    let flat = with_item(
        "<gIBSCBSMono><gMonoRet><qBCMonoRet>350.0000</qBCMonoRet><adRemIBSRet>0.1500</adRemIBSRet>\
         <vIBSMonoRet>52.50</vIBSMonoRet><adRemCBSRet>0.2512</adRemCBSRet><vCBSMonoRet>87.92</vCBSMonoRet>\
         </gMonoRet></gIBSCBSMono>",
        "",
    );
    assert_contains(
        &flat,
        &["IBS MONO RET ANT\n350 UN", "IBS MONO RET ANT\n0,15/UN", "CBS MONO RET ANT\n0,2512/UN", "87,92"],
    );

    let biofuel = with_item(
        "<gIBSCBSMono><gIBSMonoAdRem><gpBioDiferenca><qBCBioComb>40.0000</qBCBioComb>\
         <vIBSDiferenca>6.01</vIBSDiferenca></gpBioDiferenca></gIBSMonoAdRem><gCBSMonoAdRem><gpBioDiferenca>\
         <qBCBioComb>41.0000</qBCBioComb><vCBSDiferenca>7.02</vCBSDiferenca></gpBioDiferenca></gCBSMonoAdRem>\
         </gIBSCBSMono>",
        "",
    );
    assert_contains(&biofuel, &["IBS DIF BIO\n40 UN", "CBS DIF BIO\n41 UN", "IBS DIF BIO\n6,01", "CBS DIF BIO\n7,02"]);

    let retained = with_item(
        "<gIBSCBSMono><gIBSMonoAdValorem><gMonoReten><vBCMonoReten>100.00</vBCMonoReten>\
         <pAliqMonoReten>1.0000</pAliqMonoReten><vIBSMonoReten>1.23</vIBSMonoReten></gMonoReten>\
         </gIBSMonoAdValorem></gIBSCBSMono>",
        "",
    );
    assert_eq!(retained.matches("IBS MONO RET\n1,23").count(), 1);

    let totals = edited(|xml| {
        xml.replace(
            "</IBSCBSTot>",
            "<gMono><vIBSMono>1.00</vIBSMono><vCBSMono>2.00</vCBSMono><vIBSMonoReten>3.00</vIBSMonoReten>\
             <vCBSMonoReten>4.00</vCBSMonoReten><vIBSMonoRet>150.00</vIBSMonoRet><vCBSMonoRet>250.00</vCBSMonoRet>\
             </gMono><gTribSN><vIBSSN>5.00</vIBSSN><vCBSSN>6.00</vCBSSN></gTribSN></IBSCBSTot>",
        )
    });
    assert_contains(
        &document_text(&totals),
        &["IBS MONOFÁSICO RETIDO ANTERIORMENTE\n150,00", "CBS MONOFÁSICA RETIDA ANTERIORMENTE\n250,00"],
    );
    assert_full_size(&totals);
}

#[test]
fn selective_tax_accepts_the_other_specific_rate_tag() {
    let text = with_item(
        "",
        "<IS><vBCIS>0.00</vBCIS><pIS>0.0000</pIS><pISEspec>0.5000</pISEspec><uTrib>LT</uTrib>\
         <qTrib>50</qTrib><vIS>25.00</vIS></IS>",
    );
    assert_contains(&text, &["IS 50 LT", "IS 0,50/LT", "IS 25,00"]);
    assert!(!text.contains("IS 0,00"));
}

#[test]
fn assessment_regime_follows_the_xml() {
    let label = "TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS";
    for (code, expected) in [
        ("1", "1 - REGIME REGULAR"),
        ("2", "2 - OPÇÃO PENDENTE, CRT 1"),
        ("3", "3 - OPÇÃO PENDENTE, CRT 2"),
        ("4", "4 - OPÇÃO PENDENTE, REG. REGULAR"),
        ("7", "7"),
    ] {
        let tag = format!("</CRT><tpRegimeIBSCBS>{code}</tpRegimeIBSCBS>");
        let document = edited(|xml| xml.replace("</CRT>", &tag));
        assert_contains(&document_text(&document), &[&format!("{label}\n{expected}\nDESTINATÁRIO")]);
        assert_full_size(&document);
    }
    assert_contains(&text_of("nfe-ibs-cbs-is.xml"), &[&format!("{label}\nDESTINATÁRIO")]);
}

#[test]
fn pickup_and_delivery_places_are_printed() {
    let place = |tag: &str, name: &str| {
        format!(
            "<{tag}><CNPJ>12222333000144</CNPJ><xNome>{name}</xNome><xLgr>RUA DO {name}</xLgr><nro>77</nro>\
             <xBairro>PORTO</xBairro><cMun>3204005</cMun><xMun>PANCAS</xMun><UF>ES</UF><CEP>29750000</CEP>\
             <fone>2733334444</fone><IE>123456789</IE></{tag}>"
        )
    };
    let places = place("retirada", "ARMAZEM") + &place("entrega", "CANTEIRO");
    let text = document_text(&edited(|xml| xml.replace("</dest>", &format!("</dest>{places}"))));
    let (_, pickup) = text.split_once("INFORMAÇÕES DO LOCAL DE RETIRADA").unwrap();
    let (pickup, delivery) = pickup.split_once("INFORMAÇÕES DO LOCAL DE ENTREGA").unwrap();
    let (delivery, _) = delivery.split_once("FATURA / DUPLICATAS").unwrap();
    for (block, name) in [(pickup, "ARMAZEM"), (delivery, "CANTEIRO")] {
        let street = format!("RUA DO {name}, 77");
        assert_contains(
            block,
            &[
                name,
                &street,
                "12.222.333/0001-44",
                "PORTO",
                "29750-000",
                "PANCAS",
                "(27) 3333-4444",
                "\nES\n",
                "123456789",
            ],
        );
    }
    assert!(!text_of("nfe-ibs-cbs-is.xml").contains("INFORMAÇÕES DO LOCAL"));
}

#[test]
fn totals_that_explain_the_note_value_are_printed() {
    let document = edited(|xml| {
        xml.replace("<vII>0.00", "<vII>140.00")
            .replace("<vIPIDevol>0.00", "<vIPIDevol>97.50")
            .replace("<vICMSDeson>0.00", "<vICMSDeson>180.00")
    });
    assert_contains(
        &document_text(&document),
        &[
            "VALOR DO IPI DEVOLVIDO\n97,50",
            "VALOR DO IMPOSTO DE IMPORTAÇÃO\n140,00",
            "VALOR DO ICMS DESONERADO\n180,00",
        ],
    );
    assert_full_size(&document);
    let plain = text_of("nfe-ibs-cbs-is.xml");
    assert!(!["IPI DEVOLVIDO", "IMPORTAÇÃO", "DESONERADO"].iter().any(|label| plain.contains(label)));
}

#[test]
fn denied_notes_name_the_denial_protocol() {
    let denied = |xml: String| xml.replace("<cStat>100<", "<cStat>302<");
    let text = document_text(&edited(denied));
    assert_contains(&text, &["PROTOCOLO DE DENEGAÇÃO DE USO\n999999999999990", "USO DENEGADO"]);
    assert!(!text.contains("PROTOCOLO DE AUTORIZAÇÃO"));
    let on_security_paper = document_text(&edited(|xml| denied(xml).replace("<tpEmis>1<", "<tpEmis>5<")));
    assert_contains(&on_security_paper, &["Protocolo de denegação de uso: 999999999999990"]);
    assert!(!on_security_paper.contains("Protocolo de autorização"));
}

#[test]
fn foreign_phones_are_not_masked() {
    let text = document_text(&edited(|xml| {
        xml.replace("<UF>ES</UF>", "<UF>EX</UF>").replace("<fone>99999999990</fone>", "<fone>15551234567</fone>")
    }));
    assert_contains(&text, &["FONE / FAX\n15551234567\n"]);
}

#[test]
fn security_paper_keeps_the_stamp_area_empty_on_every_page() {
    let document = edited_sample("nfe-iso88591.xml", |xml| xml.replace("<tpEmis>1<", "<tpEmis>5<"));
    let stamp = Rect::new(125.0, 247.1, 85.0, 49.9);
    assert!(document.pages.len() > 1);
    for (index, page) in document.pages.iter().enumerate() {
        assert!(!page.iter().any(|item| touches(item, &stamp)), "folha {}", index + 1);
    }
    let text = document_text(&document);
    assert!(!text.contains("RESERVADO AO FISCO"));
    assert_contains(&text, &["INFORMAÇÕES COMPLEMENTARES", "970 0004"]);
}

#[test]
fn access_key_falls_back_to_the_protocol_and_then_to_the_raw_id() {
    let key = "43260911222333000181550010002941411857181085";
    let grouped = "CHAVE DE ACESSO\n4326 0911 2223 3300 0181 5500 1000 2941 4118 5718 1085";
    let id = format!(" Id=\"NFe{key}\"");
    let cut = format!(" Id=\"NFe{}\"", &key[..43]);
    for replacement in ["", &cut] {
        let document = edited(|xml| xml.replace(&id, replacement));
        assert_contains(&document_text(&document), &[grouped]);
        assert_eq!(barcodes(&document.pages[0]).len(), 1);
        assert!(!document_text(&document).contains("PROTOCOLO DE OUTRO DOCUMENTO"));
    }
    let unreadable = edited(|xml| xml.replace(&id, &cut).replace("chNFe>", "outro>"));
    assert_contains(&document_text(&unreadable), &[&format!("CHAVE DE ACESSO\nNFe{}\n", &key[..43])]);
    assert!(barcodes(&unreadable.pages[0]).is_empty());
}

#[test]
fn foreign_addresses_name_the_country() {
    let abroad = |xml: String| {
        let (head, recipient) = xml.split_once("<enderDest>").unwrap();
        let (address, tail) = recipient.split_once("</enderDest>").unwrap();
        let address = address.replace("<UF>ES<", "<UF>EX<").replace("<xPais>BRASIL<", "<xPais>URUGUAI<");
        format!("{head}<enderDest>{address}</enderDest>{tail}")
    };
    let city = |document: Document| {
        let text = document_text(&document);
        text.split_once("MUNICÍPIO\n").unwrap().1.lines().next().unwrap().to_owned()
    };
    let domestic = city(edited_sample("nfe-contingencia-epec.xml", |xml| xml));
    assert_eq!(domestic, "Pancas");
    assert_eq!(city(edited_sample("nfe-contingencia-epec.xml", abroad)), "Pancas - URUGUAI");
    let unnamed = |xml: String| abroad(xml).replace("<xPais>URUGUAI</xPais>", "");
    assert_eq!(city(edited_sample("nfe-contingencia-epec.xml", unnamed)), "Pancas");
}

fn notes_of(edit: impl FnOnce(String) -> String) -> String {
    let document = edited_sample("nfe-contingencia-epec.xml", edit);
    assert_full_size(&document);
    assert_inside_paper(&document);
    document_text(&document).split_once("INFORMAÇÕES COMPLEMENTARES").unwrap().1.to_owned()
}

#[test]
fn notes_issued_by_the_tax_office_name_it() {
    let with = |office: &str| {
        let office = format!("</emit><avulsa>{office}</avulsa>");
        notes_of(|xml| xml.replace("</emit>", &office))
    };
    let complete = with(
        "<CNPJ>12222333000144</CNPJ><xOrgao>SECRETARIA FICTICIA</xOrgao><matr>778899</matr><xAgente>FULANO</xAgente>\
         <fone>2733334444</fone><UF>ES</UF><nDAR>556677</nDAR><dEmi>2026-08-09</dEmi><vDAR>1234.50</vDAR>\
         <repEmi>AGENCIA CENTRO</repEmi><dPag>2026-08-10</dPag>",
    );
    assert_contains(
        &complete,
        &["NF-e avulsa emitida por: SECRETARIA FICTICIA - AGENCIA CENTRO - ES - CNPJ 12.222.333/0001-44 - \
             Fone: (27) 3333-4444\nAgente: FULANO - matrícula 778899\n\
             DAR: 556677 - emissão 09/08/2026 - valor 1.234,50 - pagamento 10/08/2026"],
    );
    let partial = with("<xOrgao>SECRETARIA FICTICIA</xOrgao>");
    assert_contains(&partial, &["NF-e avulsa emitida por: SECRETARIA FICTICIA"]);
    assert!(!partial.contains("Agente:") && !partial.contains("DAR:"));
}

#[test]
fn references_export_and_purchase_reach_the_notes_once() {
    let first = "35260811222333000181550010000002131630000758";
    let grouped = "3526 0811 2223 3300 0181 5500 1000 0002 1316 3000 0758";
    let second = "35260811222333000181570010000002121630000752";
    let with = |stated: &str| {
        let references = format!(
            "<NFref><refNFe>{first}</refNFe></NFref><NFref><refCTe>{second}</refCTe></NFref><NFref><refNF>\
             <cUF>35</cUF><AAMM>1403</AAMM><CNPJ>12222333000144</CNPJ><mod>01</mod><serie>2</serie><nNF>45</nNF>\
             </refNF></NFref></ide>"
        );
        let groups = format!(
            "</transp><infAdic><infCpl>{stated}</infCpl></infAdic><exporta><UFSaidaPais>ES</UFSaidaPais>\
             <xLocExporta>PORTO FICTICIO</xLocExporta><xLocDespacho>ARMAZEM 9</xLocDespacho></exporta>\
             <compra><xNEmp>2026NE01</xNEmp><xPed>77</xPed><xCont>C-15/2026</xCont></compra>"
        );
        notes_of(|xml| xml.replace("</ide>", &references).replace("</transp>", &groups))
    };
    let complete = with("Pedido: 771");
    assert_contains(
        &complete,
        &[
            "Pedido: 771\nDocumentos referenciados: ",
            "; modelo 01 série 2 nº 45 emissão (AAMM) 1403 CNPJ / CPF 12.222.333/0001-44\n\
             Local de embarque: PORTO FICTICIO - ES\nLocal de despacho: ARMAZEM 9\nNota de empenho: 2026NE01\n\
             Pedido: 77\nContrato: C-15/2026",
        ],
    );
    let stated = with(&format!("REF. {first} E PEDIDO 77, LOCAL DE EMBARQUE PORTO FICTICIO/ES"));
    assert_contains(&stated, &["Documentos referenciados: 3526 0811 2223 3300 0181 5700"]);
    assert!(!stated.contains("Pedido: 77") && !stated.contains("Local de embarque:"));
    assert!(complete.contains(grouped) && !stated.contains(grouped));
}

fn numbered(xml: &str, tag: &str, prefix: &str) -> String {
    let open = format!("<{tag}>");
    let mut pieces = xml.split(open.as_str());
    let mut out = pieces.next().unwrap().to_owned();
    for (index, piece) in pieces.enumerate() {
        out += &format!("{open}{prefix}{index:03}{}", &piece[piece.find('<').unwrap()..]);
    }
    out
}

#[test]
fn every_product_is_printed_once_across_page_breaks() {
    let count = std::fs::read_to_string(sample("nfe-iso88591.xml")).unwrap().matches("<det ").count();
    for longest_note in [1, 90, 400] {
        let document = edited_sample("nfe-iso88591.xml", |xml| {
            let xml = numbered(&numbered(&xml, "cProd", "COD"), "xProd", "PRODUTO");
            let mut pieces = xml.split("</imposto>");
            let mut out = pieces.next().unwrap().to_owned();
            for (index, piece) in pieces.enumerate() {
                let note = "detalhe ".repeat(index * 37 % longest_note);
                out += &format!("</imposto><infAdProd>INICIO{index:03} {note}FIM{index:03}</infAdProd>{piece}");
            }
            out
        });
        assert!(document.pages.len() > 1);
        assert_inside_paper(&document);
        let text = document_text(&document);
        let position = |index: usize| {
            let row = format!("COD{index:03}\nPRODUTO{index:03}\n");
            assert_eq!(text.matches(&row).count(), 1, "{row}");
            for marker in ["COD", "PRODUTO", "INICIO", "FIM"] {
                assert_eq!(text.matches(&format!("{marker}{index:03}")).count(), 1, "{marker}{index:03}");
            }
            text.find(&row).unwrap()
        };
        let positions: Vec<usize> = (0..count).map(position).collect();
        assert!(positions.is_sorted());
    }
}
