use super::{TEST_NOTICE, tax_id_of};
use crate::access_key::AccessKey;
use crate::canvas::{Canvas, Document, STROKE};
use crate::flow::{Column, Field, Flow, Row, Setup};
use crate::format;
use crate::geometry::{A4, Rect};
use crate::text::{Align, Fonts, Style};
use crate::xml::Element;

const DEEPEST_DETAIL: usize = 16;
const MARGIN: f32 = 18.0;
const TITLE: Style = Style::bold(14.0);
const SUBTITLE: Style = Style::regular(9.0);
const NOTICE: Style = Style::bold(9.0);
const TITLE_HEIGHT: f32 = 7.0;
const SUBTITLE_HEIGHT: f32 = 5.0;
const NOTICE_HEIGHT: f32 = 6.0;
const DISCLAIMER: Style = Style::regular(7.0);
const DISCLAIMER_HEIGHT: f32 = 4.0;
const NO_OFFICIAL_FORM: &str =
    "Impressão para simples conferência, sem modelo oficial. Não substitui o arquivo XML do evento.";
const HEADER_GAP: f32 = 3.0;
const FIELD_HEIGHT: f32 = 7.5;
const VALUE_POINTS: f32 = 9.0;
const NO_RESPONSE: &str = "Este arquivo não contém a resposta da SEFAZ. \
    Não há nele comprovação de que o evento foi registrado.";
const REJECTED: &str = "EVENTO REJEITADO PELA SEFAZ – NÃO REGISTRADO";
const UNPROVEN: &str = "SEM COMPROVAÇÃO DE REGISTRO DO EVENTO NA SEFAZ";
const FOREIGN: &str = "A RESPOSTA DA SEFAZ REFERE-SE A OUTRO EVENTO – SEM COMPROVAÇÃO DE REGISTRO";
const ISSUED_BY_TAX_OFFICE: &str = "NF-e avulsa";
const EVENTS: [&str; 7] = [
    "evento/infEvento",
    "eventoCTe/infEvento",
    "eventoMDFe/infEvento",
    "infEvento",
    "cancNFe/infCanc",
    "cancCTe/infCanc",
    "infCanc",
];
const RESPONSES: [&str; 5] = ["retEvento", "retEventoCTe", "retEventoMDFe", "retCancNFe", "retCancCTe"];
const PLACED: [&str; 6] = ["descEvento", "nProt", "xCorrecao", "infCorrecao", "xJust", "xCondUso"];

struct Family {
    namespace: &'static str,
    key: &'static str,
    acronym: &'static str,
    name: &'static str,
}

const NFE: Family = Family {
    namespace: "http://www.portalfiscal.inf.br/nfe",
    key: "chNFe",
    acronym: "NF-e",
    name: "Nota Fiscal Eletrônica",
};
const NFCE: Family = Family { acronym: "NFC-e", name: "Nota Fiscal de Consumidor Eletrônica", ..NFE };
const CTE: Family = Family {
    namespace: "http://www.portalfiscal.inf.br/cte",
    key: "chCTe",
    acronym: "CT-e",
    name: "Conhecimento de Transporte Eletrônico",
};
const CTE_OS: Family =
    Family { acronym: "CT-e OS", name: "Conhecimento de Transporte Eletrônico para Outros Serviços", ..CTE };
const GTVE: Family = Family { acronym: "GTV-e", name: "Guia de Transporte de Valores Eletrônica", ..CTE };
const MDFE: Family = Family {
    namespace: "http://www.portalfiscal.inf.br/mdfe",
    key: "chMDFe",
    acronym: "MDF-e",
    name: "Manifesto Eletrônico de Documentos Fiscais",
};

pub fn render(root: Element, fonts: &Fonts) -> Option<Document> {
    let info = root.first_of(&EVENTS);
    let is_old_cancellation = info.name() == "infCanc";
    let mut family = [NFE, CTE, MDFE]
        .into_iter()
        .find(|family| info.namespace() == family.namespace || info.at(family.key).exists())?;
    let raw_key = info.text(family.key);
    let key = AccessKey::parse(raw_key);
    match key.as_ref().map(AccessKey::model) {
        Some("65") => family = NFCE,
        Some("67") => family = CTE_OS,
        Some("64") => family = GTVE,
        _ => {}
    }

    let details = if is_old_cancellation { info } else { info.at("detEvento") };
    let body = details.children().find(|group| group.name().starts_with("ev")).unwrap_or(details);
    let response = response_to(info, raw_key, family.key, root);
    let is_foreign = contradicts(info, response, family.key);
    let code = if is_old_cancellation { "110111" } else { info.text("tpEvento") };
    let stated_name = if is_foreign { "" } else { response.text("xEvento") };
    let name = match first_filled([body.text("descEvento"), stated_name, description(&family, code)]) {
        "" => format!("Evento {code}").trim().to_owned(),
        text => text.to_owned(),
    };
    let registration = match response.text("cStat") {
        _ if is_foreign => Some(FOREIGN),
        "101" | "151" if is_old_cancellation => None,
        "134" | "135" | "136" | "155" => None,
        "" | "128" => Some(UNPROVEN),
        _ => Some(REJECTED),
    };
    let test = (info.text("tpAmb") == "2").then_some(TEST_NOTICE);
    let notices: Vec<&str> = test.into_iter().chain(registration).collect();

    let header_height =
        TITLE_HEIGHT + SUBTITLE_HEIGHT + DISCLAIMER_HEIGHT + notices.len() as f32 * NOTICE_HEIGHT + HEADER_GAP;
    let content = Rect::new(0.0, 0.0, A4.width, A4.height).inset(MARGIN, MARGIN);
    let setup = Setup {
        paper: A4,
        content,
        header_height,
        first_page_extra: 0.0,
        field_height: FIELD_HEIGHT,
        value_points: VALUE_POINTS,
        body_points: 8.0,
    };
    let mut flow = Flow::new(fonts, setup);

    flow.section("Documento referenciado");
    let shown_key = key.as_ref().map_or_else(|| raw_key.to_owned(), AccessKey::grouped);
    flow.fields(&[
        Field::new("CHAVE DE ACESSO", shown_key, 4.0).bold(),
        Field::new("PROTOCOLO DE AUTORIZAÇÃO", body.text("nProt"), 1.6),
    ]);
    if let Some(key) = &key {
        let issuer = match key.issuer() {
            "" => ISSUED_BY_TAX_OFFICE.to_owned(),
            issuer => format::tax_id(issuer),
        };
        flow.fields(&[
            Field::new("DOCUMENTO", family.acronym, 0.8),
            Field::new("NÚMERO", key.number(), 1.0),
            Field::new("SÉRIE", key.series(), 0.6),
            Field::new("CNPJ / CPF DO EMITENTE", issuer, 1.6),
        ]);
    }

    flow.section("Identificação do evento");
    let environment = Field::new("AMBIENTE", environment(info.text("tpAmb")), 1.1);
    if is_old_cancellation {
        flow.fields(&[environment, Field::new("VERSÃO", info.parent().attribute("versao"), 0.7)]);
    } else {
        flow.fields(&[
            Field::new("CÓDIGO", code, 1.0),
            Field::new("SEQUÊNCIA", info.text("nSeqEvento"), 0.8),
            Field::new("DATA E HORA", format::date_time(info.text("dhEvento")), 1.7),
            Field::new("CNPJ / CPF DO AUTOR", tax_id_of(info), 1.7),
            Field::new("ÓRGÃO", info.text("cOrgao"), 0.6),
            environment,
            Field::new(
                "VERSÃO",
                first_filled([info.text("verEvento"), details.attribute("versaoEvento"), details.attribute("versao")]),
                0.7,
            ),
        ]);
    }

    flow.section("Conteúdo do evento");
    for (label, tag) in [("TEXTO DA CORREÇÃO", "xCorrecao"), ("JUSTIFICATIVA", "xJust")] {
        let text = body.text(tag);
        if !text.is_empty() {
            flow.text_box(label, text, 16.0);
        }
    }
    let corrections: Vec<Row> = body.all("infCorrecao").map(correction).collect();
    if !corrections.is_empty() {
        let columns = [
            Column::text("GRUPO", 1.0),
            Column::text("CAMPO", 1.0),
            Column::code("ITEM", 0.4),
            Column::text("NOVO VALOR", 3.0),
        ];
        flow.table(&columns, corrections);
    }
    let mut rows = Vec::new();
    let unplaced = |element: &Element| !is_old_cancellation && !PLACED.contains(&element.name());
    for element in body.children().filter(unplaced) {
        collect_details(element, "", 0, &mut rows);
    }
    if !rows.is_empty() {
        flow.table(&[Column::text("CAMPO", 1.2), Column::text("CONTEÚDO", 3.0)], rows);
    }

    let terms = body.text("xCondUso");
    if !terms.is_empty() {
        flow.section("Condições de uso");
        flow.text_box("TEXTO LEGAL", terms, 0.0);
    }

    flow.section("Registro na SEFAZ");
    if response.exists() {
        let received = response.first_text(&["dhRegEvento", "dhRecbto"]);
        flow.fields(&[
            Field::new("PROTOCOLO DO EVENTO", response.text("nProt"), 2.0).bold(),
            Field::new("DATA E HORA DA RESPOSTA", format::date_time_in_zone_of(received, info.text("dhEvento")), 2.0),
            Field::new("STATUS", response.text("cStat"), 0.7),
        ]);
        flow.text_box("MOTIVO", response.text("xMotivo"), FIELD_HEIGHT);
    } else {
        flow.text_box("SITUAÇÃO", NO_RESPONSE, FIELD_HEIGHT);
    }

    let number = key.map(|key| key.number()).unwrap_or_default();
    let title = format::join([&*name, &format::join([family.acronym, &number], " ")], " - ");
    let origin = format!("Evento de {} ({})", family.name, family.acronym);
    Some(flow.finish(title, |canvas, page, total| {
        draw_header(canvas, content, &name, &origin, &notices, page, total);
    }))
}

fn response_to<'a>(event: Element<'a>, key: &str, key_tag: &str, root: Element<'a>) -> Element<'a> {
    let batch = root.at("retEnvEvento");
    let replies: Vec<Element> = root
        .children()
        .chain(batch.children())
        .filter(|reply| RESPONSES.contains(&reply.name()))
        .map(|reply| reply.first_of(&["infEvento", "infCanc"]))
        .filter(Element::exists)
        .collect();
    let answers = |reply: &Element<'a>| {
        !key.is_empty()
            && reply.text(key_tag) == key
            && reply.text("tpEvento") == event.text("tpEvento")
            && !contradicts(event, *reply, key_tag)
    };
    match replies.as_slice() {
        [single] => *single,
        several => several.iter().copied().find(answers).unwrap_or(batch),
    }
}

fn contradicts(event: Element, reply: Element, key_tag: &str) -> bool {
    [key_tag, "tpEvento", "nSeqEvento", "tpAmb"].into_iter().any(|tag| {
        let (own, stated) = (event.text(tag), reply.text(tag));
        !own.is_empty() && !stated.is_empty() && own.trim_start_matches('0') != stated.trim_start_matches('0')
    })
}

fn draw_header(
    canvas: &mut Canvas,
    mut area: Rect,
    title: &str,
    origin: &str,
    notices: &[&str],
    page: usize,
    total: usize,
) {
    canvas.line(area.take_top(TITLE_HEIGHT), title, TITLE, Align::Center);
    let subtitle = area.take_top(SUBTITLE_HEIGHT);
    canvas.line(subtitle, origin, SUBTITLE, Align::Center);
    if total > 1 {
        canvas.line(subtitle, &format!("FOLHA {page}/{total}"), SUBTITLE, Align::Right);
    }
    canvas.line(area.take_top(DISCLAIMER_HEIGHT), NO_OFFICIAL_FORM, DISCLAIMER, Align::Center);
    for notice in notices {
        canvas.line(area.take_top(NOTICE_HEIGHT), notice, NOTICE, Align::Center);
    }
    canvas.horizontal(area.x, area.y + HEADER_GAP / 2.0, area.width, STROKE);
}

fn first_filled<'a>(values: impl IntoIterator<Item = &'a str>) -> &'a str {
    values.into_iter().find(|value| !value.is_empty()).unwrap_or("")
}

fn environment(code: &str) -> &str {
    match code {
        "1" => "Produção",
        "2" => "Homologação",
        other => other,
    }
}

fn description(family: &Family, code: &str) -> &'static str {
    match (family.key, code) {
        ("chNFe" | "chCTe", "110110") => "Carta de Correção",
        (_, "110111") => "Cancelamento",
        ("chNFe", "110001") => "Cancelamento de Evento",
        ("chNFe", "110112") => "Cancelamento por substituição",
        ("chNFe", "110130") => "Comprovante de Entrega da NF-e",
        ("chNFe", "110131") => "Cancelamento do Comprovante de Entrega da NF-e",
        ("chNFe", "110140") => "EPEC",
        ("chNFe", "110150") => "Ator interessado na NF-e",
        ("chNFe", "110192") => "Insucesso na Entrega da NF-e",
        ("chNFe", "110193") => "Cancelamento Insucesso na Entrega da NF-e",
        ("chNFe", "110300") => "Vinculação Pagamento",
        ("chNFe", "110750") => "ECONF",
        ("chNFe", "110751") => "Cancelamento Conciliação Financeira",
        ("chNFe", "210200") => "Confirmação da Operação",
        ("chNFe", "210210") => "Ciência da Operação",
        ("chNFe", "210220") => "Desconhecimento da Operação",
        ("chNFe", "210240") => "Operação não Realizada",
        ("chCTe", "110113") => "EPEC",
        ("chCTe", "110160") => "Registro Multimodal",
        ("chCTe", "110170") => "Informações da GTV",
        ("chCTe", "110180") => "Comprovante de Entrega do CT-e",
        ("chCTe", "110181") => "Cancelamento do Comprovante de Entrega do CT-e",
        ("chCTe", "110190") => "Insucesso na Entrega do CT-e",
        ("chCTe", "110191") => "Cancelamento do Insucesso de Entrega do CT-e",
        ("chCTe", "110300") => "Vinculação do Pagamento",
        ("chCTe", "110301") => "Cancelamento da vinculação do pagamento",
        ("chCTe", "211110") => "Apropriação Crédito Presumido",
        ("chCTe", "211111") => "Estorno da Apropriação do Crédito Presumido",
        ("chCTe", "610110") => "Prestação do Serviço em Desacordo",
        ("chCTe", "610111") => "Cancelamento Prestação do Serviço em Desacordo",
        ("chMDFe", "110112") => "Encerramento",
        ("chMDFe", "110114") => "Inclusão Condutor",
        ("chMDFe", "110115") => "Inclusão DF-e",
        ("chMDFe", "110116") => "Pagamento Operação MDF-e",
        ("chMDFe", "110117") => "Confirmação Serviço Transporte",
        ("chMDFe", "110118") => "Alteração Pagamento Serviço MDFe",
        _ => "",
    }
}

fn correction(element: Element) -> Row {
    ["grupoAlterado", "campoAlterado", "nroItemAlterado", "valorAlterado"]
        .map(|tag| element.text(tag).to_owned())
        .into()
}

fn collect_details(element: Element, owner: &str, depth: usize, rows: &mut Vec<Row>) {
    if depth > DEEPEST_DETAIL {
        return;
    }
    let name = element.name();
    let mut push = |name: &str, value: &str| {
        if !value.is_empty() {
            let label = format::join([owner, detail_label(name)], " - ");
            rows.push([label, detail_value(name, value)].into());
        }
    };
    push("nItem", first_filled([element.attribute("nItem"), element.attribute("numItem")]));
    push("nOcor", element.attribute("nOcor"));
    push("nPag", element.attribute("nPag"));
    push("idTransacao", element.attribute("idTransacao"));
    push(name, element.value());
    let owner = match name {
        "dest" => "Destinatário",
        "toma3" | "toma4" | "toma04" | "toma" => "Tomador",
        "condutor" => "Condutor",
        "rem" => "Remetente",
        "gIBS" | "gIBSCredPres" => "IBS",
        "gCBS" | "gCBSCredPres" => "CBS",
        "gControleEstoque" => "Estoque",
        _ => owner,
    };
    for child in element.children() {
        let is_invoice_total = name == "dest" && ["vNF", "vICMS", "vST"].contains(&child.name());
        let owner = if is_invoice_total { "" } else { owner };
        collect_details(child, owner, depth + 1, rows);
    }
}

fn detail_value(name: &str, value: &str) -> String {
    let is_amount =
        |prefix: char| name.strip_prefix(prefix).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
    match name {
        "CNPJBasePSP" => value.to_owned(),
        _ if name.starts_with("CNPJ") || name == "CPF" => format::tax_id(value),
        _ if name.starts_with("ch") || name == "refNFe" => {
            AccessKey::parse(value).map_or_else(|| value.to_owned(), |key| key.grouped())
        }
        _ if name.starts_with('d') => format::date_time(value),
        _ if is_amount('v') => format::money(value),
        _ if is_amount('p') => format::percent(value),
        _ if name.starts_with('q') => format::quantity(value),
        _ => value.to_owned(),
    }
}

fn detail_label(name: &str) -> &str {
    match name {
        "cAut" => "Código de autorização",
        "cClassTrib" => "Código de classificação tributária",
        "cClassTribReg" => "Código de classificação tributária regular",
        "cCredPres" => "Código do crédito presumido",
        "chaveAcesso" => "Chave de acesso",
        "cMotivo" => "Código do motivo",
        "cMun" => "Código do município",
        "cMunCarrega" => "Código do município de carregamento",
        "cMunDescarga" => "Código do município de descarregamento",
        "cMunEnteGov" => "Código do município do ente público",
        "cOrgaoAutor" => "Órgão do autor",
        "chCTe" => "Chave do CT-e",
        "chMDFe" => "Chave do MDF-e",
        "chNFe" => "Chave da NF-e",
        "chNFeRef" => "Chave da NF-e substituta",
        "CNPJBasePSP" => "CNPJ base da instituição de pagamento",
        "CNPJIPEF" => "CNPJ da instituição de pagamento do frete",
        "CNPJIF" => "CNPJ da instituição financeira",
        "CNPJPag" => "CNPJ do pagador",
        "CNPJReceb" => "CNPJ do recebedor do pagamento",
        "CST" => "Código de situação tributária",
        "CSTReg" => "Código de situação tributária regular",
        "codAgencia" => "Agência bancária",
        "codBanco" => "Banco",
        "cUF" => "Código da UF",
        "cUFEnteGov" => "Código da UF do ente público",
        "cUniao" => "Código da União",
        "dhEmi" => "Data e hora de emissão",
        "dhEntrega" => "Data e hora da entrega",
        "dhHashComprovante" | "dhHashEntrega" => "Data e hora do hash da entrega",
        "dhHashTentativaEntrega" => "Data e hora do hash da tentativa",
        "dhTentativaEntrega" => "Data e hora da tentativa de entrega",
        "dPag" => "Data do pagamento",
        "dPerda" => "Data da ocorrência",
        "dPrevEntrega" => "Data de previsão de entrega",
        "dtEnc" => "Data de encerramento",
        "dVenc" => "Data de vencimento",
        "hashComprovante" | "hashEntrega" => "Hash da entrega",
        "hashTentativaEntrega" => "Hash da tentativa de entrega",
        "idEstrangeiro" => "Identificação de estrangeiro",
        "IE" => "Inscrição estadual",
        "idEvento" => "Identificador do evento",
        "idTransacao" => "Identificador da transação",
        "indAceitacao" => "Indicador de aceitação",
        "indAntecipaAdiant" => "Indicador de antecipação do adiantamento",
        "indDeferimento" => "Indicador de deferimento",
        "indEncPorTerceiro" => "Encerramento por terceiro",
        "indInternalizacao" => "Indicador de internalização",
        "indPag" => "Forma de pagamento",
        "indQuitacao" => "Indicador de quitação",
        "indDesacordoOper" => "Prestação em desacordo",
        "latGPS" | "latitude" => "Latitude",
        "longGPS" | "longitude" => "Longitude",
        "modal" => "Modal",
        "nDoc" => "Número do documento",
        "nItem" => "Item",
        "nOcor" => "Número da ocorrência",
        "nPag" => "Número do pagamento",
        "nParcela" => "Número da parcela",
        "nProtCTe" => "Protocolo do CT-e",
        "nroViagem" => "Número da viagem",
        "nTentativa" => "Número da tentativa",
        "qtdeItem" | "qtde" | "qConsumo" | "qPerecimento" | "qNaoFornecida" | "qImobilizado" | "qComb" => "Quantidade",
        "pAliqEfetIBSMun" => "Alíquota efetiva do IBS do município",
        "pAliqEfetIBSUF" => "Alíquota efetiva do IBS da UF",
        "pAliqEfetRegCBS" => "Alíquota efetiva regular da CBS",
        "pAliqEfetRegIBSMun" => "Alíquota efetiva regular do IBS do município",
        "pAliqEfetRegIBSUF" => "Alíquota efetiva regular do IBS da UF",
        "pCBSSN" => "Alíquota da CBS no Simples Nacional",
        "pCredPres" => "Percentual do crédito presumido",
        "pIBSSN" => "Alíquota do IBS no Simples Nacional",
        "pParticipacao" => "Percentual de participação",
        "PIX" => "Chave PIX",
        "qtdViagens" => "Quantidade de viagens",
        "refNFe" => "Chave da NF-e referenciada",
        "tBand" => "Bandeira do cartão",
        "toma" => "Tipo de tomador",
        "tpAntecip" => "Tipo de antecipação das parcelas",
        "tpAutor" => "Tipo de autor",
        "tpAutorizacao" => "Tipo de autorização",
        "tpComp" => "Tipo do componente",
        "tpCTe" => "Tipo do CT-e",
        "tpEventoAut" => "Código do evento cancelado",
        "tpMeioPgto" | "tPag" => "Código do meio de pagamento",
        "tpMotivo" => "Código do motivo",
        "tpNF" => "Tipo de operação",
        "tpRBSN" => "Tipo de receita bruta do Simples Nacional",
        "unidade" | "uConsumo" | "uPerecimento" | "uNaoFornecida" | "uImobilizado" | "uComb" => "Unidade",
        "UFPag" => "UF do pagador",
        "UFReceb" => "UF do recebedor",
        "UFFim" => "UF de término",
        "UFIni" => "UF de início",
        "vAdiant" => "Valor do adiantamento",
        "vBC" | "vBCCredPres" => "Base de cálculo",
        "vCarga" => "Valor da carga",
        "vComp" => "Valor do componente",
        "vCBS" => "Valor da CBS",
        "vCBSPendSusp" => "Valor da CBS pendente ou suspenso",
        "vCBSSN" => "Valor da CBS no Simples Nacional",
        "vCBSSNtot" => "Valor total da CBS no Simples Nacional",
        "vCBSSNtotPendSusp" => "Valor total da CBS pendente ou suspenso",
        "vCredCBS" => "Valor do crédito de CBS",
        "vCredIBS" => "Valor do crédito de IBS",
        "vCredPresCBS" => "Valor do crédito presumido de CBS",
        "vCredPresIBS" => "Valor do crédito presumido de IBS",
        "vCredPres" => "Valor do crédito presumido",
        "vContrato" => "Valor do contrato",
        "verAplic" => "Versão do aplicativo",
        "vIBS" => "Valor do IBS",
        "vIBSPendSusp" => "Valor do IBS pendente ou suspenso",
        "vIBSSN" => "Valor do IBS no Simples Nacional",
        "vIBSSNtot" => "Valor total do IBS no Simples Nacional",
        "vIBSSNtotPendSusp" => "Valor total do IBS pendente ou suspenso",
        "vICMS" => "Valor do ICMS",
        "vICMSST" | "vST" => "Valor do ICMS ST",
        "vIS" => "Valor do IS",
        "vNF" => "Valor da nota",
        "vPag" => "Valor do pagamento",
        "vParcela" => "Valor da parcela",
        "vRBSNitem" => "Receita bruta do Simples Nacional",
        "vRBSNtot" => "Receita bruta total do Simples Nacional",
        "vTPrest" => "Valor da prestação",
        "vTribIBSMun" => "Valor do IBS do município",
        "vTribIBSUF" => "Valor do IBS da UF",
        "vTribRegCBS" => "Valor regular da CBS",
        "vTribRegIBSMun" => "Valor regular do IBS do município",
        "vTribRegIBSUF" => "Valor regular do IBS da UF",
        "xComp" => "Descrição do componente",
        "xDecPag" => "Declaração de pagamento",
        "xJustMotivo" => "Justificativa do motivo",
        "xMotivo" => "Motivo",
        "xMunCarrega" => "Município de carregamento",
        "xMunDescarga" => "Município de descarregamento",
        "xNome" => "Nome",
        "xObs" => "Observação",
        "xPag" => "Descrição do pagamento",
        "xRegistro" => "Registro",
        _ if name.starts_with("nProt") => "Protocolo do evento referenciado",
        other => other,
    }
}
