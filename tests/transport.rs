use fiscaldoc::canvas::{Document, Item};
use fiscaldoc::documents::{open, parse};
use fiscaldoc::text::Fonts;
use std::path::PathBuf;

const TEST_WORDING: &str = "EMITIDO EM AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL";

fn sample(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)
}

fn open_sample(name: &str) -> Document {
    open(&sample(name), &Fonts::new().unwrap()).unwrap()
}

fn edited(name: &str, from: &str, to: &str) -> Document {
    let xml = std::fs::read_to_string(sample(name)).unwrap();
    assert!(xml.contains(from), "ausente na amostra: {from}");
    parse(&xml.replace(from, to), &Fonts::new().unwrap()).unwrap()
}

fn page_text(page: &[Item]) -> String {
    let texts = page.iter().filter_map(|item| match item {
        Item::Text { content, .. } => Some(content.as_str()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("\n")
}

fn text(document: &Document) -> String {
    document.pages.iter().map(|page| page_text(page)).collect::<Vec<_>>().join("\n")
}

fn assert_contains(text: &str, expected: &[&str]) {
    for value in expected {
        assert!(text.contains(value), "ausente: {value}");
    }
}

#[test]
fn dacte_prints_the_whole_service() {
    let text = text(&open_sample("cte-400-subcontratacao.xml"));
    assert_contains(
        &text,
        &[
            "DACTE",
            "MODELO\n57\nSÉRIE\n1\nNÚMERO\n000.091.724\nFL\n1/2\nDATA E HORA DE EMISSÃO\n14/09/2026 09:18:37",
            "INSC. SUFRAMA DESTINATÁRIO\n210987654",
            "Consulta em https://www.cte.fazenda.gov.br/portal",
            "6352 - PRESTACAO DE SERVICO DE TRANSPORTE",
            "PR - CURITIBA",
            "JVE › REG",
            "4126 0912 2223 3300 0144 5700 1000 0917 2417 4114 6449",
            "999999999999990 - 14/09/2026 09:19:02",
            "1 - Subcontratação",
            "EXPEDIDOR",
            "14.222.333/0001-70",
            "TOMADOR DO SERVIÇO (OUTROS)",
            "AVENIDA DOS IPES, 100",
            "FRAGIL - NAO EMPILHAR",
            "PESO BRUTO (KG)\n8.420",
            "60 - ICMS cobrado por substituição tributária",
            "264,25",
            "19,82",
            "2.224,12",
            "NF de Produtor",
            "4471",
            "Conhecimento Avulso",
            "4126 0917 2223 3300 0168 5700 1000 0402 2117 4114 1411",
            "001 - 14/10/2026 - 1.101,05",
            "PEDIDO: PC-4471",
            "12345678",
        ],
    );
}

#[test]
fn dacte_reads_every_icms_group() {
    let outra_uf = "<ICMSOutraUF><CST>90</CST><pRedBCOutraUF>10.00</pRedBCOutraUF><vBCOutraUF>777.77</vBCOutraUF>\
        <pICMSOutraUF>17.00</pICMSOutraUF><vICMSOutraUF>132.22</vICMSOutraUF></ICMSOutraUF><ICMS00>";
    let document = edited("cte-400-rodoviario.xml", "<ICMS00>", outra_uf);
    assert_contains(&text(&document), &["90 - ICMS Outra UF", "777,77", "17,00", "132,22", "10,00"]);
    let document =
        edited("cte-400-rodoviario.xml", "<ICMS00>", "<ICMSSN><CST>90</CST><indSN>1</indSN></ICMSSN><ICMS00>");
    assert_contains(
        &text(&document),
        &["90 - Simples Nacional\nBASE DE CÁLCULO\nALÍQUOTA DO ICMS (%)\nVALOR DO ICMS\n"],
    );
    let document = edited("cte-400-rodoviario.xml", "<ICMS00>", "<ICMS45><CST>51</CST></ICMS45><ICMS00>");
    assert_contains(&text(&document), &["51 - ICMS diferido"]);
}

#[test]
fn dacte_describes_other_documents_and_units() {
    let outros = "<infDoc><infOutros><tpDoc>65</tpDoc><nDoc>7788</nDoc></infOutros>\
        <infOutros><tpDoc>99</tpDoc><descOutros>ROMANEIO</descOutros></infOutros>";
    assert_contains(
        &text(&edited("cte-400-rodoviario.xml", "<infDoc>", outros)),
        &["NFC-e\n12.222.333/0001-44\n7788", "ROMANEIO"],
    );
    let units = edited("cte-400-rodoviario.xml", "<cUnid>01</cUnid>", "<cUnid>02</cUnid>");
    assert_contains(&text(&units), &["PESO BRUTO (KG)\n8.420.000\n"]);
    assert!(!text(&units).contains("TON"));
}

fn with_weight(entries: &str) -> String {
    let original = "<infQ><cUnid>01</cUnid><tpMed>PESO BRUTO</tpMed><qCarga>8420.0000</qCarga></infQ>";
    text(&edited("cte-400-rodoviario.xml", original, entries))
}

#[test]
fn dacte_converts_tonnes_to_kilograms() {
    let entry = |unit: &str, kind: &str, amount: &str| {
        format!("<infQ><cUnid>{unit}</cUnid><tpMed>{kind}</tpMed><qCarga>{amount}</qCarga></infQ>")
    };
    let all = [("PESO BRUTO", "8.4200"), ("PESO BASE DE CALCULO", "0.5"), ("PESO AFERIDO", "12.3456")]
        .map(|(kind, amount)| entry("02", kind, amount))
        .concat();
    assert_contains(
        &with_weight(&all),
        &["PESO BRUTO (KG)\n8.420\nPESO BASE CÁLCULO (KG)\n500\nPESO AFERIDO (KG)\n12.345,6\n"],
    );
    let both = entry("02", "PESO BRUTO", "9.0000") + &entry("01", "PESO BRUTO", "8420.0000");
    assert_contains(&with_weight(&both), &["PESO BRUTO (KG)\n8.420\n", "PESO BRUTO\n9 TON"]);
    let simplified = edited("cte-simplificado.xml", "<cUnid>01</cUnid>", "<cUnid>02</cUnid>");
    assert_contains(&text(&simplified), &["PESO AFERIDO (KG)\n8.420.000\n"]);
}

#[test]
fn dacte_counts_volumes_whatever_their_description() {
    let boxes = edited("cte-400-rodoviario.xml", "<tpMed>VOLUMES</tpMed>", "<tpMed>CAIXAS</tpMed>");
    assert_contains(&text(&boxes), &["QUANTIDADE DE VOLUMES (UN)\n184\n", "CAIXAS\n184 UN"]);
    let simplified = text(&open_sample("cte-simplificado.xml"));
    assert_contains(&simplified, &["QUANTIDADE DE VOLUMES (UN)\n12\n", "Paletes\n12 UN"]);
    let several = "<tpMed>CAIXAS</tpMed><qCarga>1.0000</qCarga></infQ><infQ><cUnid>03</cUnid><tpMed>SACAS</tpMed>";
    let several = text(&edited("cte-400-rodoviario.xml", "<tpMed>VOLUMES</tpMed>", several));
    assert_contains(&several, &["QUANTIDADE DE VOLUMES (UN)\nCAIXAS\n1 UN\nSACAS\n184 UN"]);
}

#[test]
fn dacte_prints_air_details() {
    let text = text(&open_sample("cte-400-aereo.xml"));
    assert_contains(
        &text,
        &[
            "INFORMAÇÕES ESPECÍFICAS DO MODAL AÉREO",
            "NÚMERO OPERACIONAL DO CONHECIMENTO AÉREO\n12345678901",
            "NÚMERO DA MINUTA\n000123456",
            "CLASSE DA TARIFA\nG - Tarifa Geral\nCÓDIGO DA TARIFA\n0001\nVALOR DA TARIFA\n1.850,00",
            "DATA PREVISTA DE ENTREGA\n16/09/2026",
            "RETIRA\nSIM",
            "RETIRADA NO TERMINAL DE CARGAS DO AEROPORTO",
            "CARACTERÍSTICA ADICIONAL DO SERVIÇO\nENTREGA URGENTE",
            "DIMENSÃO\n120X080X060",
            "02 - Artigo perigoso conforme Declaração do Expedidor anexa",
            "10 - Baterias de íons de lítio em conformidade com a Seção II da PI965 - CAO",
            "INFORMAÇÕES SOBRE OS ARTIGOS PERIGOSOS",
            "3480\n4 CAIXAS\n12,5\nKG",
        ],
    );
}

#[test]
fn dacte_prints_waterway_details() {
    let text = text(&open_sample("cte-400-aquaviario.xml"));
    assert_contains(
        &text,
        &[
            "INFORMAÇÕES ESPECÍFICAS DO MODAL AQUAVIÁRIO",
            "MV ATLANTICO SUL",
            "IDENTIFICAÇÃO DA BALSA\nBALSA 07, BALSA 11",
            "VALOR DO AFRMM\n176,17",
            "MSCU1234565\nLAC7781, LAC7782",
        ],
    );
}

#[test]
fn dacte_prints_the_documents_of_each_container() {
    let xml = std::fs::read_to_string(sample("cte-400-aquaviario.xml")).unwrap();
    let (before, rest) = xml.split_once("</infCarga><infDoc>").unwrap();
    let (_, after) = rest.split_once("</infDoc>").unwrap();
    let xml = format!("{before}</infCarga>{after}");
    let fonts = Fonts::new().unwrap();
    let electronic = text(&parse(&xml, &fonts).unwrap());
    assert!(!electronic.contains("DOCUMENTOS ORIGINÁRIOS"));
    let row = "MSCU1234565\nNF-e\n12.222.333/0001-44\n1\n000.294.020\n\
        4126 0912 2223 3300 0144 5500 1000 2940 2011 0000 0206";
    assert_contains(&electronic, &["DOCUMENTOS POR CONTÊINER", "MSCU1234565\nLAC7781, LAC7782", row]);

    let paper = "<detCont><nCont>MSCU7654321</nCont><infDoc>\
        <infNF><serie>2</serie><nDoc>4471</nDoc></infNF><infNF><serie>2</serie><nDoc>4472</nDoc></infNF>\
        </infDoc></detCont><detCont><nCont>MSCU1112223</nCont></detCont><tpNav>";
    let mixed = text(&parse(&xml.replace("<tpNav>", paper), &fonts).unwrap());
    let rows = ["4471", "4472"].map(|number| format!("MSCU7654321\nNF\n12.222.333/0001-44\n2\n{number}"));
    assert_contains(&mixed, &[row, &rows[0], &rows[1]]);
    assert_eq!(mixed.matches("MSCU1112223").count(), 1);

    let without = text(&parse(&xml.replace("infDoc>", "semDoc>"), &fonts).unwrap());
    assert!(!without.contains("DOCUMENTOS POR CONTÊINER"));
}

#[test]
fn dacte_prints_railway_details_and_new_vehicles() {
    let text_of = |from: &str, to: &str| text(&edited("cte-400-ferroviario.xml", from, to));
    let mutual = text(&open_sample("cte-400-ferroviario.xml"));
    assert_contains(
        &mutual,
        &[
            "INFORMAÇÕES ESPECÍFICAS DO MODAL FERROVIÁRIO",
            "TIPO DE TRÁFEGO\n1 - Mútuo\nFLUXO FERROVIÁRIO\nFLX202644",
            "FERROVIA RESPONSÁVEL PELO FATURAMENTO\n1 - Ferrovia de origem",
            "FERROVIA EMITENTE DO CT-E\n1 - Ferrovia de origem",
            "VALOR DO FRETE\n2.202,10",
            "FER1\n14.222.333/0001-70\n999999999990\nATACADO BOREAL LTDA ME",
            "INFORMAÇÕES SOBRE OS VEÍCULOS NOVOS TRANSPORTADOS",
            "9BWZZZ377VT004251\n01 - BRANCO\n001234\n98.500,00\n820,00",
            "9BWZZZ377VT004252\n05 - PRATA",
        ],
    );
    let outside = text_of("<tpTraf>1</tpTraf>", "<tpTraf>9</tpTraf><vFrete>77.50</vFrete>");
    assert_contains(&outside, &["TIPO DE TRÁFEGO\n9\n", "VALOR DO FRETE\n77,50"]);
}

#[test]
fn dacte_prints_multimodal_details() {
    let text = text(&open_sample("cte-400-multimodal.xml"));
    assert_contains(
        &text,
        &[
            "NÚMERO DO CERTIFICADO DO OPERADOR (COTM)\nCOTM000123",
            "INDICADOR NEGOCIÁVEL\n1 - Negociável",
            "SEGURADORA EXEMPLO SA\nCNPJ DA SEGURADORA\n14.222.333/0001-70",
            "NÚMERO DA APÓLICE\nAPL55120\nNÚMERO DA AVERBAÇÃO\nAV99012",
        ],
    );
}

#[test]
fn dacte_keeps_foreign_phones_as_informed() {
    let xml = std::fs::read_to_string(sample("cte-400-rodoviario.xml")).unwrap();
    let start = xml.find("<dest>").unwrap();
    let end = start + xml[start..].find("</dest>").unwrap();
    let foreign = "<dest><xNome>ACME</xNome><fone>15551234567</fone><enderDest><UF>EX</UF></enderDest>";
    let render = |recipient: &str| {
        let xml = format!("{}{recipient}{}", &xml[..start], &xml[end..]);
        text(&parse(&xml, &Fonts::new().unwrap()).unwrap())
    };
    assert_contains(&render(foreign), &["FONE\n15551234567"]);
    assert_contains(&render(&foreign.replace("EX", "SP")), &["FONE\n(15) 55123-4567"]);
}

#[test]
fn dacte_resolves_the_payer_by_code() {
    let original = "<toma>3</toma>";
    let document = edited("cte-400-rodoviario.xml", original, "<toma>0</toma>");
    assert_contains(&text(&document), &["TOMADOR DO SERVIÇO (REMETENTE)"]);
    let text = text(&open_sample("cte-300-rodoviario.xml"));
    assert_contains(&text, &["TOMADOR DO SERVIÇO (DESTINATÁRIO)"]);
}

#[test]
fn dacte_identifies_related_waybills() {
    let text_of = |name| text(&open_sample(name));
    assert_contains(
        &text_of("cte-400-complemento.xml"),
        &[
            "1 - CT-e de Complemento de Valores",
            "CT-E COMPLEMENTADO",
            "4126 0911 2223 3300 0181 5700 1000 0917 2417 4114 6440",
        ],
    );
    assert_contains(
        &text_of("cte-400-substituto.xml"),
        &[
            "3 - CT-e de Substituição",
            "CT-E SUBSTITUÍDO (COM ALTERAÇÃO DO TOMADOR)",
            "4126 0911 2223 3300 0181 5700 1000 0917 2317 4114 6435",
        ],
    );
    let key = "41260911222333000181570010000917231741146435";
    let grouped = "4126 0911 2223 3300 0181 5700 1000 0917 2317 4114 6435";
    let penalty = format!("<gMultaJuros><chCTeRef>{key}</chCTeRef></gMultaJuros></ide>");
    for name in ["cte-400-rodoviario.xml", "cte-simplificado.xml"] {
        let penalty = text(&edited(name, "</ide>", &penalty));
        assert_contains(&penalty, &["CT-E REFERENCIADO (MULTA E JUROS)", grouped]);
    }
    let annulled = format!("<infCteSub><refCteAnu>{key}</refCteAnu></infCteSub></infCTeNorm>");
    let annulled = text(&edited("cte-300-rodoviario.xml", "</infCTeNorm>", &annulled));
    assert_contains(&annulled, &["CT-E DE ANULAÇÃO", grouped]);
}

#[test]
fn special_situations_are_announced() {
    let homologation = text(&open_sample("cte-400-homologacao.xml"));
    assert_contains(&homologation, &[TEST_WORDING]);

    let contingency = text(&open_sample("cte-400-contingencia.xml"));
    assert_contains(
        &contingency,
        &[
            "DACTE em Contingência - impresso em decorrência de problemas técnicos",
            "PROTOCOLO: 999999999999990 - 14/09/2026 09:19:02",
            "Início da contingência: 14/09/2026 07:22:00",
            "Motivo da contingência: TEXTO DE AMOSTRA",
        ],
    );
    let notice_for = |emission: &str| {
        text(&edited("cte-400-rodoviario.xml", "<tpEmis>1</tpEmis>", &format!("<tpEmis>{emission}</tpEmis>")))
    };
    assert_contains(&notice_for("2"), &["EMITIDO EM CONTINGÊNCIA OFF-LINE"]);
    assert_contains(&notice_for("4"), &["DACTE impresso em contingência - EPEC regularmente recebido pela SVC"]);
    assert!(!notice_for("7").to_uppercase().contains("CONTINGÊNCIA"));
    assert!(!text(&open_sample("cte-400-rodoviario.xml")).contains("HOMOLOGAÇÃO"));
}

#[test]
fn damdfe_contingency_states_the_deadline_until_authorized() {
    let deadline = "Obrigatória a autorização em 168 horas após esta emissão (14/09/2026 08:40:11)";
    let authorized = text(&open_sample("mdfe-300-contingencia.xml"));
    assert_contains(&authorized, &["EMISSÃO EM CONTINGÊNCIA", "PROTOCOLO: 999999999999990"]);
    assert!(!authorized.contains(deadline));
    let pending = text(&edited("mdfe-300-contingencia.xml", "protMDFe", "outro"));
    assert_contains(&pending, &["EMISSÃO EM CONTINGÊNCIA", deadline]);
    assert!(!pending.contains("PROTOCOLO"));
}

#[test]
fn simplified_dacte_lists_every_delivery() {
    let text = text(&open_sample("cte-simplificado.xml"));
    assert_contains(
        &text,
        &[
            "5 - CT-e Simplificado",
            "TOMADOR DO SERVIÇO (OUTROS)\nOPERADORA LOGISTICA AURORA LTDA",
            "INSC. SUFRAMA\n200123456",
            "PESO AFERIDO (KG)\n8.420",
            "Paletes\n12 UN",
            "1\nCURITIBA\nSAO PAULO\n1.500,00\n1.480,00\nFRETE PESO: 1.400,00  |  PEDAGIO: 100,00",
            "2\nCURITIBA\nCAMPINAS\n700,00\n690,00",
            "Item 1 - NF-e",
            "4126 1212 2223 3300 0144 5500 1000 2951 0210 0295 1027",
            "Item 2 - CT-e (parcial)",
            "4126 1217 2223 3300 0168 5700 1000 0403 1010 0040 3108",
            "VALOR TOTAL DA PRESTAÇÃO DO SERVIÇO\n2.200,00",
            "VALOR A RECEBER\n2.170,00",
            "VALOR DO IBS\n2,20\nVALOR DA CBS\n19,80\nVALOR TOTAL DO DF-E\n2.200,00",
            "RNTRC DA EMPRESA\n12345678",
        ],
    );
    assert!(!text.contains("REMETENTE"));
}

#[test]
fn dacte_prints_reform_and_global_fields_only_when_informed() {
    let plain = text(&open_sample("cte-400-rodoviario.xml"));
    assert!(!plain.contains("IBS") && !plain.contains("GLOBALIZADO"));
    let global = edited(
        "cte-400-rodoviario.xml",
        "<procEmi>0</procEmi>",
        "<procEmi>0</procEmi><indGlobalizado>1</indGlobalizado>",
    );
    assert_contains(&text(&global), &["CT-E GLOBALIZADO: SIM"]);
    let simple = "</vTotTrib><IBSCBS><gTribSN><gCBSSN><vCBSSN>9.90</vCBSSN></gCBSSN></gTribSN></IBSCBS>\
        <vTotDFe>2203.33</vTotDFe>";
    let document = edited("cte-400-rodoviario.xml", "</vTotTrib>", simple);
    assert_contains(&text(&document), &["CBS SIMPLES NACIONAL\n9,90\nVALOR TOTAL DO DF-E\n2.203,33"]);
}

#[test]
fn damdfe_identifies_vehicle_carrier_and_toll() {
    let owner = "<prop><CNPJ>14222333000170</CNPJ><RNTRC>87654321</RNTRC></prop><tpRod>";
    assert_contains(&text(&edited("mdfe-300-rodoviario.xml", "<tpRod>", owner)), &["ABC1D23\nPR\n87654321"]);
    let toll = "<valePed><disp><CNPJForn>12222333000144</CNPJForn><nCompra>99001122</nCompra>\
        <vValePed>132.40</vValePed></disp></valePed></infANTT>";
    assert_contains(
        &text(&edited("mdfe-300-rodoviario.xml", "</infANTT>", toll)),
        &["11.222.333/0001-81\n12.222.333/0001-44\n99001122\n132,40"],
    );
    let tons = edited("mdfe-300-rodoviario.xml", "<cUnid>01</cUnid>", "<cUnid>02</cUnid>");
    assert_contains(&text(&tons), &["PESO TOTAL (TON)"]);
}

#[test]
fn damdfe_prints_the_whole_manifest() {
    let text = text(&open_sample("mdfe-300-rodoviario.xml"));
    assert_contains(
        &text,
        &[
            "DAMDFE",
            "MODELO\n58\nSÉRIE\n1\nNÚMERO\n000.005.512\nFL\n1/1\nDATA E HORA DE EMISSÃO\n14/09/2026 08:40:11",
            "UF CARREG.\nPR\nUF DESCARREG.\nSP",
            "Modelo Rodoviário de Carga",
            "CONTROLE DO FISCO",
            "Consulte em https://dfe-portal.svrs.rs.gov.br/MDFe/consulta",
            "999999999999990 - 14/09/2026 08:41:03",
            "4126 0911 2223 3300 0181 5800 1000 0055 1213 3440 0779",
            "1 - Prestador de serviço de transporte",
            "14/09/2026 10:00:00",
            "CURITIBA",
            "ABC1D23",
            "00912345678",
            "XYZ9W87",
            "FERNANDA SOUZA ROCHA - 111.444.777-35",
            "12345678",
            "8.420",
            "148.320,55",
            "LAC0099123, LAC0099124",
            "RIBEIRAO PRETO",
            "4126 0912 2223 3300 0144 5500 1000 2950 0812 0000 0089",
            "TEXTO DE AMOSTRA",
        ],
    );
}

#[test]
fn long_document_lists_continue_with_header_and_titles() {
    for (name, title, last_key) in [
        ("cte-400-muitos-documentos.xml", "DOCUMENTOS ORIGINÁRIOS", "2940 4711 0000 0471"),
        ("mdfe-300-muitos-documentos.xml", "DOCUMENTOS FISCAIS VINCULADOS AO MANIFESTO", "2950 8912 0000 0893"),
    ] {
        let document = open_sample(name);
        assert_eq!(document.pages.len(), 2, "{name}");
        for (index, page) in document.pages.iter().enumerate() {
            let sheet = format!("FL\n{}/2", index + 1);
            assert_contains(&page_text(page), &[&sheet, title, "CHAVE DE ACESSO"]);
        }
        assert_contains(&page_text(&document.pages[1]), &[last_key]);
    }
}

#[test]
fn codes_are_large_enough_to_scan() {
    for name in [
        "cte-400-rodoviario.xml",
        "cte-400-cnpj-alfanumerico.xml",
        "mdfe-300-cnpj-alfanumerico.xml",
        "mdfe-300-contingencia.xml",
    ] {
        let document = open_sample(name);
        let mut codes = 0;
        for item in &document.pages[0] {
            match item {
                Item::Barcode { area, widths } => {
                    let modules: u32 = widths.iter().map(|width| u32::from(*width)).sum();
                    assert!(area.width >= 115.0 && area.height >= 15.0, "{name}");
                    let quiet = 10.0 * area.width / modules as f32;
                    let clear = |x: f32| !(area.x - quiet + 0.1..area.right() + quiet - 0.1).contains(&x);
                    let crossing = document.pages[0].iter().any(|item| {
                        matches!(item, Item::Bar(bar) if bar.width < 1.0
                            && bar.y < area.bottom() && bar.bottom() > area.y && !clear(bar.x))
                    });
                    assert!(!crossing, "{name}");
                    codes += 1;
                }
                Item::QrCode { area, .. } => {
                    assert!(area.width.min(area.height) >= 25.0, "{name}");
                    codes += 1;
                }
                _ => {}
            }
        }
        assert_eq!(codes, 2, "{name}");
    }
}

#[test]
fn everything_stays_inside_the_paper() {
    let fonts = Fonts::new().unwrap();
    let mut checked = 0;
    for entry in std::fs::read_dir(sample("")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("cte-") && !name.starts_with("mdfe-") {
            continue;
        }
        let document = open(&path, &fonts).unwrap();
        for item in document.pages.iter().flatten() {
            let (x, y, right, bottom) = match item {
                Item::Bar(area) | Item::Barcode { area, .. } | Item::QrCode { area, .. } => {
                    (area.x, area.y, area.right(), area.bottom())
                }
                Item::Text { x, y, block, .. } => (*x, *y, x + block.width, y + block.height),
            };
            assert!(x >= 0.0 && y >= 0.0, "{name}");
            assert!(right <= document.paper.width && bottom <= document.paper.height, "{name}");
        }
        checked += 1;
    }
    assert_eq!(checked, 22);
}

#[test]
fn long_addresses_wrap_instead_of_being_cut() {
    let district = "DISTRITO INDUSTRIAL PREFEITO ANTONIO CARLOS DE OLIVEIRA";
    let document =
        edited("cte-400-rodoviario.xml", "<xBairro>JARDIM NOVO</xBairro>", &format!("<xBairro>{district}</xBairro>"));
    let heights = document.pages[0].iter().filter_map(|item| match item {
        Item::Text { content, block, .. } if content == district => Some(block.height),
        _ => None,
    });
    let heights: Vec<f32> = heights.collect();
    assert!(!heights.is_empty() && heights.iter().all(|height| *height > 5.0), "{heights:?}");
}

#[test]
fn unbounded_lists_continue_on_the_next_page() {
    let stops: String = (1..=400).map(|i| format!("<pass><xPass>PARADA {i:03}</xPass></pass>")).collect();
    let flow = format!("<compl><fluxo><xOrig>A</xOrig>{stops}<xDest>B</xDest></fluxo>");
    let route = edited("cte-400-rodoviario.xml", "<compl>", &flow);
    let component = "<Comp><xNome>FRETE</xNome><vComp>1.00</vComp></Comp>".repeat(1500);
    let deliveries = edited("cte-simplificado.xml", "</det>", &format!("{component}</det>"));
    for document in [route, deliveries] {
        assert!(document.pages.len() > 1);
        for item in document.pages.iter().flatten() {
            if let Item::Text { y, block, content, .. } = item {
                assert!(y + block.height <= document.paper.height, "{content}");
            }
        }
    }
}

#[test]
fn missing_qr_code_is_announced_once_it_became_mandatory() {
    let missing = "QR CODE AUSENTE NO XML";
    for (name, group, issued) in [
        ("cte-400-rodoviario.xml", "infCTeSupl", "2026-09-14T09:18:37"),
        ("mdfe-300-rodoviario.xml", "infMDFeSupl", "2026-09-14T08:40:11"),
    ] {
        let xml = std::fs::read_to_string(sample(name)).unwrap();
        assert!(xml.contains(group) && xml.contains(issued));
        let without = xml.replace(group, "outro");
        let render = |xml: &str| parse(xml, &Fonts::new().unwrap()).unwrap();
        assert!(!text(&render(&xml)).contains(missing));
        assert!(!text(&render(&without.replace(issued, "2019-10-06T23:59:59"))).contains(missing));
        for document in [render(&without), render(&without.replace(issued, "2019-10-07T09:00:00"))] {
            let centre = document.pages[0].iter().find_map(|item| match item {
                Item::Text { x, y, content, block } if content == missing => {
                    Some((x + block.width / 2.0, y + block.height / 2.0))
                }
                _ => None,
            });
            let (x, y) = centre.unwrap();
            assert!((x - 189.0).abs() < 0.5 && (y - 21.0).abs() < 0.5, "{name}: {x} {y}");
        }
    }
}

#[test]
fn dacte_in_epec_contingency_states_that_the_protocol_is_missing() {
    let missing = "NÃO CONSTA NO XML – INFORMAR O PROTOCOLO DO EPEC";
    let xml = std::fs::read_to_string(sample("cte-400-rodoviario.xml")).unwrap();
    let epec = xml.replace("<tpEmis>1</tpEmis>", "<tpEmis>4</tpEmis>");
    let render = |xml: &str| text(&parse(xml, &Fonts::new().unwrap()).unwrap());
    let pending = render(&epec.replace("protCTe", "outro"));
    assert_contains(&pending, &[&format!("PROTOCOLO: {missing}"), "EPEC regularmente recebido pela SVC"]);
    assert!(!render(&epec).contains(missing));
    let offline = epec.replace("<tpEmis>4</tpEmis>", "<tpEmis>5</tpEmis>").replace("protCTe", "outro");
    assert!(!render(&offline).contains("PROTOCOLO:"));
    let manifest = std::fs::read_to_string(sample("mdfe-300-rodoviario.xml")).unwrap();
    let manifest = manifest.replace("<tpEmis>1</tpEmis>", "<tpEmis>4</tpEmis>").replace("protMDFe", "outro");
    let manifest = render(&manifest);
    assert_contains(&manifest, &["SEM PROTOCOLO DE AUTORIZAÇÃO"]);
    assert!(!manifest.contains("PROTOCOLO:"));
}

#[test]
fn access_key_comes_from_the_protocol_when_the_id_is_unusable() {
    for (name, prefix, key) in [
        ("cte-400-rodoviario.xml", "Id=\"CTe", "4126 0911 2223 3300 0181 5700 1000 0917 2317 4113 9200"),
        ("mdfe-300-rodoviario.xml", "Id=\"MDFe", "4126 0911 2223 3300 0181 5800 1000 0055 1213 3440 0779"),
    ] {
        let document = edited(name, prefix, &prefix.replace("Id", "outro"));
        assert_contains(&text(&document), &[&format!("CHAVE DE ACESSO\n{key}")]);
        assert!(document.pages[0].iter().any(|item| matches!(item, Item::Barcode { .. })), "{name}");
    }
}

#[test]
fn stand_alone_invoices_are_named_instead_of_leaving_the_issuer_blank() {
    let key = "41260976416890000189558900000012341000012345";
    let row = "NF-e avulsa\n890\n000.001.234";
    let invoice = format!("<infDoc><infNFe><chave>{key}</chave></infNFe>");
    assert_contains(&text(&edited("cte-400-rodoviario.xml", "<infDoc>", &invoice)), &[row]);
    let invoice = format!("</xMunDescarga><infNFe><chNFe>{key}</chNFe></infNFe>");
    assert_contains(&text(&edited("mdfe-300-rodoviario.xml", "</xMunDescarga>", &invoice)), &[row]);
}

#[test]
fn issuer_without_state_registration_has_no_dangling_label() {
    let xml = std::fs::read_to_string(sample("cte-400-rodoviario.xml")).unwrap();
    let (before, issuer) = xml.split_once("<emit>").unwrap();
    let without = format!("{before}<emit>{}", issuer.replacen("IE>", "outro>", 2));
    let render = |xml: &str| text(&parse(xml, &Fonts::new().unwrap()).unwrap());
    assert_contains(&render(&xml), &["CNPJ/CPF: 11.222.333/0001-81\nIE: "]);
    let without = render(&without);
    assert_contains(&without, &["CNPJ/CPF: 11.222.333/0001-81"]);
    assert!(!without.contains("IE: "));
}

#[test]
fn legacy_dacte_lists_the_documents_kept_under_the_sender() {
    let xml = std::fs::read_to_string(sample("cte-300-rodoviario.xml")).unwrap();
    let render = |documents: &str| {
        let xml = xml.replace("infDoc>", "outro>").replace("</rem>", &format!("{documents}</rem>"));
        text(&parse(&xml, &Fonts::new().unwrap()).unwrap())
    };
    let electronic = "<infNFe><chave>41260912222333000144550010002940201100000206</chave></infNFe>";
    assert_contains(
        &render(electronic),
        &["DOCUMENTOS ORIGINÁRIOS", "4126 0912 2223 3300 0144 5500 1000 2940 2011 0000 0206"],
    );
    let paper = "<infNF><mod>01</mod><serie>2</serie><nDoc>4455</nDoc><dEmi>2013-05-10</dEmi></infNF>";
    assert_contains(&render(paper), &["NF\n12.222.333/0001-44\n2\n4455\n10/05/2013"]);
    let other = "<infOutros><tpDoc>00</tpDoc><nDoc>778</nDoc></infOutros>";
    assert_contains(&render(other), &["Declaração\n12.222.333/0001-44\n778"]);
    assert!(!render("").contains("DOCUMENTOS ORIGINÁRIOS"));
}

#[test]
fn legacy_dacte_prints_road_insurance_and_payment_details() {
    let xml = std::fs::read_to_string(sample("cte-300-rodoviario.xml")).unwrap();
    let road = "<dPrev>2016-09-20</dPrev><lota>1</lota><CIOT>123456789012</CIOT>\
        <valePed><CNPJForn>12222333000144</CNPJForn><nCompra>99001122</nCompra><CNPJPg>14222333000170</CNPJPg>\
        <vValePed>132.40</vValePed></valePed>\
        <veic><RENAVAM>00912345678</RENAVAM><placa>ABC1D23</placa><tpProp>P</tpProp><tpVeic>0</tpVeic><UF>PR</UF></veic>\
        <veic><RENAVAM>00987654321</RENAVAM><placa>XYZ9W87</placa><tpProp>T</tpProp><tpVeic>1</tpVeic><UF>SC</UF>\
        <prop><CNPJ>14222333000170</CNPJ><RNTRC>87654321</RNTRC><xNome>FROTA EXEMPLO</xNome></prop></veic>\
        <lacRodo><nLacre>LACRE-R1</nLacre></lacRodo><lacRodo><nLacre>LACRE-R2</nLacre></lacRodo>\
        <moto><xNome>MOTORISTA TESTE</xNome><CPF>11144477735</CPF></moto></rodo>";
    let insurance = "<seg><respSeg>4</respSeg><xSeg>SEGURADORA EXEMPLO</xSeg><nApol>APOL99</nApol>\
        <nAver>AVERB7</nAver><vCarga>1500.00</vCarga></seg><infModal";
    let legacy = xml
        .replace("</rodo>", road)
        .replace("<infModal", insurance)
        .replace("<mod>57</mod>", "<forPag>1</forPag><mod>57</mod>");
    let render = |xml: &str| text(&parse(xml, &Fonts::new().unwrap()).unwrap());
    assert_contains(
        &render(&legacy),
        &[
            "CIOT\n123456789012\nLOTAÇÃO\nSIM\nDATA PREVISTA DE ENTREGA\n20/09/2016",
            "MOTORISTA\nMOTORISTA TESTE - 111.444.777-35",
            "LACRES\nLACRE-R1, LACRE-R2",
            "Tração\nABC1D23\nPR\n00912345678",
            "Reboque\nXYZ9W87\nSC\n00987654321\n87654321\nFROTA EXEMPLO - 14.222.333/0001-70",
            "12.222.333/0001-44\n99001122\n14.222.333/0001-70\n132,40",
            "4 - Emitente do CT-e\nSEGURADORA EXEMPLO\nAPOL99\nAVERB7\n1.500,00",
            "FORMA DE PAGAMENTO\n1 - A pagar",
        ],
    );
    let paid_by_issuer = legacy.replace("<CNPJPg>14222333000170</CNPJPg>", "");
    assert_contains(&render(&paid_by_issuer), &["12.222.333/0001-44\n99001122\n11.222.333/0001-81\n132,40"]);
    let current = render(&xml);
    for title in ["CIOT", "LOTAÇÃO", "VEÍCULOS", "VALE-PEDÁGIO", "SEGURO", "FORMA DE PAGAMENTO"] {
        assert!(!current.contains(title), "{title}");
    }
}

#[test]
fn dacte_names_the_previous_paper_documents_of_older_layouts() {
    for (code, name) in [
        ("00", "CTRC"),
        ("01", "CTAC"),
        ("02", "ACT"),
        ("03", "NF Modelo 7"),
        ("04", "NF Modelo 27"),
        ("05", "Conhecimento Aéreo Nacional"),
        ("06", "CTMC"),
        ("99", "Outros"),
        ("77", "77"),
    ] {
        let paper = format!("<idDocAntPap><tpDoc>{code}</tpDoc><nDoc>5566</nDoc></idDocAntPap><idDocAntPap>");
        let document = edited("cte-400-subcontratacao.xml", "<idDocAntPap>", &paper);
        assert_contains(&text(&document), &[&format!("\n{name}\n17.222.333/0001-68\n5566")]);
    }
}

fn grouped(key: &str) -> String {
    key.as_bytes().chunks(4).map(|group| std::str::from_utf8(group).unwrap()).collect::<Vec<_>>().join(" ")
}

fn linked_key(number: usize) -> String {
    format!("4126091222233300014455001{number:09}1{number:08}0")
}

fn with_many_documents(name: &str, count: usize) -> String {
    let xml = std::fs::read_to_string(sample(name)).unwrap();
    let (start, tag) = if name.starts_with("cte") { ("<infDoc>", "chave") } else { ("</xMunDescarga>", "chNFe") };
    let documents: String =
        (1..=count).map(|number| format!("<infNFe><{tag}>{}</{tag}></infNFe>", linked_key(number))).collect();
    xml.replacen(start, &format!("{start}{documents}"), 1)
}

#[test]
fn every_linked_document_is_printed_once_across_page_breaks() {
    let fonts = Fonts::new().unwrap();
    for name in ["cte-400-muitos-documentos.xml", "mdfe-300-muitos-documentos.xml"] {
        let document = parse(&with_many_documents(name, 300), &fonts).unwrap();
        assert!(document.pages.len() > 3, "{name}");
        let text = text(&document);
        for number in 1..=300 {
            let row = format!("NF-e\n12.222.333/0001-44\n1\n000.000.{number:03}\n{}\n", grouped(&linked_key(number)));
            assert_eq!(text.matches(&row).count(), 1, "{name} {row}");
            assert_eq!(text.matches(&grouped(&linked_key(number))).count(), 1, "{name} {number}");
        }
        let original = std::fs::read_to_string(sample(name)).unwrap();
        let tree = roxmltree::Document::parse(&original).unwrap();
        let documents = tree.descendants().filter(|node| node.tag_name().name() == "infNFe");
        let keys: Vec<String> =
            documents.map(|node| grouped(node.first_element_child().unwrap().text().unwrap())).collect();
        assert!(keys.len() > 40);
        for key in keys {
            assert_eq!(text.matches(&key).count(), 1, "{name} {key}");
        }
    }
}

#[test]
fn every_page_identifies_the_document_and_its_authorization() {
    let fonts = Fonts::new().unwrap();
    for (name, key, protocol) in [
        (
            "cte-400-muitos-documentos.xml",
            "41260911222333000181570010000917231741139200",
            "999999999999990 - 14/09/2026 09:19:02",
        ),
        (
            "mdfe-300-muitos-documentos.xml",
            "41260911222333000181580010000055121334400779",
            "999999999999990 - 14/09/2026 08:41:03",
        ),
    ] {
        let production = with_many_documents(name, 150);
        let test = production.replace("<tpAmb>1</tpAmb>", "<tpAmb>2</tpAmb>");
        let unanswered = production.replace("infProt>", "outro>");
        let authorized = format!("PROTOCOLO DE AUTORIZAÇÃO DE USO\n{protocol}");
        let numbered = format!("PROTOCOLO: {protocol}");
        let missing = "SEM PROTOCOLO DE AUTORIZAÇÃO – SEM VALOR FISCAL";
        for (xml, stated) in [
            (&production, vec![authorized.as_str()]),
            (&test, vec![TEST_WORDING, numbered.as_str()]),
            (&unanswered, vec![missing]),
        ] {
            let document = parse(xml, &fonts).unwrap();
            let total = document.pages.len();
            assert!(total > 2, "{name}");
            for (index, page) in document.pages.iter().enumerate() {
                let text = page_text(page);
                assert_contains(&text, &stated);
                assert_contains(
                    &text,
                    &[
                        &format!("FL\n{}/{total}\n", index + 1),
                        &format!("CHAVE DE ACESSO\n{}\n", grouped(key)),
                        "INDUSTRIA E COMERCIO ZENITE SA\nTRAVESSA DO MIRANTE, 2986\n",
                        "CNPJ/CPF: 11.222.333/0001-81\nIE: 9999999990\n",
                    ],
                );
                let expected = fiscaldoc::code128::encode(key);
                let barcodes =
                    page.iter().filter(|item| matches!(item, Item::Barcode { widths, .. } if *widths == expected));
                assert_eq!(barcodes.count(), 1, "{name}");
                assert_eq!(page.iter().filter(|item| matches!(item, Item::QrCode { .. })).count(), 1, "{name}");
            }
        }
    }
}

struct Person {
    name: &'static str,
    tax_id: (&'static str, &'static str),
    digit: usize,
    state: &'static str,
}

impl Person {
    fn details(&self, address_tag: &str) -> String {
        let Self { name, tax_id: (tax_id, _), digit, state } = self;
        format!(
            "<CNPJ>{tax_id}</CNPJ><IE>{digit}00200300</IE><xNome>EMPRESA {name}</xNome><fone>413000000{digit}</fone>\
             <{address_tag}><xLgr>RUA {name}</xLgr><nro>{digit}7</nro><xBairro>BAIRRO {name}</xBairro>\
             <xMun>CIDADE {name}</xMun><CEP>8001000{digit}</CEP><UF>{state}</UF><xPais>PAIS {name}</xPais></{address_tag}>"
        )
    }

    fn place(&self) -> String {
        let Self { name, digit, state, .. } = self;
        format!(
            "BAIRRO\nBAIRRO {name}\nMUNICÍPIO - UF\nCIDADE {name} - {state}\nPAÍS\nPAIS {name}\nCEP\n80010-00{digit}\n"
        )
    }

    fn identity(&self) -> String {
        let Self { tax_id: (_, tax_id), digit, .. } = self;
        format!("CNPJ / CPF\n{tax_id}\nINSCRIÇÃO ESTADUAL\n{digit}00200300\nFONE\n(41) 3000-000{digit}\n")
    }

    fn street(&self) -> String {
        format!("ENDEREÇO\nRUA {}, {}7\n", self.name, self.digit)
    }
}

fn with_group(xml: &str, tag: &str, content: &str) -> String {
    let (before, rest) = xml.split_once(&format!("<{tag}>")).unwrap();
    let (_, after) = rest.split_once(&format!("</{tag}>")).unwrap();
    format!("{before}<{tag}>{content}</{tag}>{after}")
}

#[test]
fn dacte_puts_each_participant_under_its_own_label() {
    let person = |name, digit, tax_id, state| Person { name, tax_id, digit, state };
    let sender = person("ALFA", 1, ("13222333000107", "13.222.333/0001-07"), "RS");
    let recipient = person("BETA", 2, ("16222333000103", "16.222.333/0001-03"), "SP");
    let dispatcher = person("GAMA", 3, ("14222333000170", "14.222.333/0001-70"), "SC");
    let receiver = person("DELTA", 4, ("15222333000132", "15.222.333/0001-32"), "MG");
    let payer = person("SIGMA", 5, ("12222333000144", "12.222.333/0001-44"), "PR");
    let mut xml = std::fs::read_to_string(sample("cte-400-subcontratacao.xml")).unwrap();
    for (tag, address, person) in [
        ("rem", "enderReme", &sender),
        ("dest", "enderDest", &recipient),
        ("exped", "enderExped", &dispatcher),
        ("receb", "enderReceb", &receiver),
    ] {
        xml = with_group(&xml, tag, &person.details(address));
    }
    let xml = with_group(&xml, "toma4", &format!("<toma>4</toma>{}", payer.details("enderToma")));
    let fonts = Fonts::new().unwrap();
    let page = text(&parse(&xml, &fonts).unwrap());

    let pair = |left: (&str, &Person), right: (&str, &Person)| {
        let names = [left, right].map(|(label, person)| format!("{label}\nEMPRESA {}\n", person.name)).concat();
        let rows = [Person::street, Person::place, Person::identity].map(|row| row(left.1) + &row(right.1)).concat();
        names + &rows
    };
    let other =
        format!("TOMADOR DO SERVIÇO (OUTROS)\nEMPRESA SIGMA\n{}{}{}", payer.identity(), payer.street(), payer.place());
    assert_contains(
        &page,
        &[
            "INÍCIO DA PRESTAÇÃO\nPR - CURITIBA\nTÉRMINO DA PRESTAÇÃO\nSP - SAO PAULO\n",
            &pair(("REMETENTE", &sender), ("DESTINATÁRIO", &recipient)),
            &pair(("EXPEDIDOR", &dispatcher), ("RECEBEDOR", &receiver)),
            &other,
        ],
    );

    let (before, rest) = xml.split_once("<toma4>").unwrap();
    let (_, after) = rest.split_once("</toma4>").unwrap();
    for (code, role, person) in [
        ("0", "REMETENTE", &sender),
        ("1", "EXPEDIDOR", &dispatcher),
        ("2", "RECEBEDOR", &receiver),
        ("3", "DESTINATÁRIO", &recipient),
    ] {
        let xml = format!("{before}<toma3><toma>{code}</toma></toma3>{after}");
        let expected =
            format!("TOMADOR DO SERVIÇO ({role})\nEMPRESA {}\n{}", person.name, person.identity() + &person.street());
        assert_contains(&text(&parse(&xml, &fonts).unwrap()), &[&expected]);
    }
}

#[test]
fn dacte_puts_each_amount_under_its_own_label() {
    let mut xml = std::fs::read_to_string(sample("cte-400-subcontratacao.xml")).unwrap();
    let reduced = "<ICMS20><CST>20</CST><pRedBC>15.00</pRedBC><vBC>1871.79</vBC><pICMS>12.00</pICMS>\
        <vICMS>224.61</vICMS></ICMS20>";
    xml = with_group(&xml, "ICMS", reduced);
    let quantities: String = [
        ("00", "CUBAGEM", "4.5000"),
        ("03", "VOLUMES", "505.0000"),
        ("01", "PESO AFERIDO", "303.0000"),
        ("01", "PESO BASE DE CALCULO", "202.0000"),
        ("01", "PESO BRUTO", "101.0000"),
    ]
    .map(|(unit, kind, amount)| {
        format!("<infQ><cUnid>{unit}</cUnid><tpMed>{kind}</tpMed><qCarga>{amount}</qCarga></infQ>")
    })
    .concat();
    let cargo =
        format!("<vCarga>148320.55</vCarga><proPred>PNEUMATICOS</proPred><xOutCat>FRAGIL</xOutCat>{quantities}");
    xml = with_group(&xml, "infCarga", &cargo);
    let invoice = "<nFat>FAT-77</nFat><vOrig>2202.10</vOrig><vDesc>102.10</vDesc><vLiq>2100.00</vLiq>";
    xml = with_group(&xml, "fat", invoice);
    for (from, to) in [
        ("<vRec>2202.10", "<vRec>2100.05"),
        ("<vIBSUF>2.20", "<vIBSUF>2.21"),
        ("<vIBSMun>0.00", "<vIBSMun>0.33"),
        ("<vIBS>2.20", "<vIBS>2.54"),
    ] {
        assert!(xml.contains(from), "{from}");
        xml = xml.replace(from, to);
    }
    assert_contains(
        &text(&parse(&xml, &Fonts::new().unwrap()).unwrap()),
        &[
            "PRODUTO PREDOMINANTE\nPNEUMATICOS\nOUTRAS CARACTERÍSTICAS DA CARGA\nFRAGIL\n\
             VALOR TOTAL DA CARGA\n148.320,55\nPESO BRUTO (KG)\n101\nPESO BASE CÁLCULO (KG)\n202\n\
             PESO AFERIDO (KG)\n303\nCUBAGEM (M³)\n4,5\nQUANTIDADE DE VOLUMES (UN)\n505\n",
            "FRETE PESO\n1.850,00\nPEDAGIO\n132,40\nGRIS\n219,70\n\
             VALOR TOTAL DA PRESTAÇÃO DO SERVIÇO\n2.202,10\nVALOR A RECEBER\n2.100,05\n",
            "CLASSIFICAÇÃO TRIBUTÁRIA DO SERVIÇO\n20 - Tributação com BC reduzida do ICMS\n\
             BASE DE CÁLCULO\n1.871,79\nALÍQUOTA DO ICMS (%)\n12,00\nVALOR DO ICMS\n224,61\n\
             % RED. BC. CALC.\n15,00\nVALOR APROX. DOS TRIBUTOS\n418,40\n",
            "BASE DE CÁLCULO\n2.202,10\nIBS UF\n2,21\nIBS MUNICÍPIO\n0,33\nVALOR DO IBS\n2,54\n\
             VALOR DA CBS\n19,82\nVALOR TOTAL DO DF-E\n2.224,12\n",
            "NÚMERO DA FATURA\nFAT-77\nVALOR ORIGINAL\n2.202,10\nVALOR DO DESCONTO\n102,10\n\
             VALOR LÍQUIDO\n2.100,00\n",
        ],
    );
}
