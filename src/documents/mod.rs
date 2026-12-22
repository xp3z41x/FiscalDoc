mod dacte;
mod damdfe;
mod danfe;
mod event;
mod nfce;
mod transport;

use crate::access_key::AccessKey;
use crate::canvas::Document;
use crate::format;
use crate::text::Fonts;
use crate::xml::{self, Element};
use roxmltree::ParsingOptions;
use std::fmt;
use std::io;
use std::path::Path;

const LONGEST_EXCERPT: usize = 32;
const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;
const WITHOUT_VALUE: &str = "SEM VALOR FISCAL";
const TEST_ENVIRONMENT: &str = "EMITIDO EM AMBIENTE DE HOMOLOGAÇÃO";
const TEST_NOTICE: &str = "EMITIDO EM AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL";
const DOCUMENT_ELEMENTS: [&str; 7] = ["NFe", "CTe", "CTeSimp", "MDFe", "evento", "cancNFe", "cancCTe"];
const INFORMATION_ELEMENTS: [&str; 5] = ["infNFe", "infCte", "infMDFe", "infEvento", "infCanc"];
const UNSUPPORTED_ELEMENTS: [&str; 2] = ["CTeOS", "GTVe"];
const MISSING_KEY: &str = "CHAVE DE ACESSO AUSENTE NO XML";
const MISSING_EPEC: &str = "NÃO CONSTA NO XML – INFORMAR O PROTOCOLO DO EPEC";
const MISSING_QR_CODE: &str = "QR CODE AUSENTE NO XML";
const FISCAL_NAMESPACE: &str = "portalfiscal.inf.br";
const IN_USE_CODES: [i32; 2] = [32, 33];

#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    Unreadable,
    InUse,
    TooLarge,
    InvalidXml,
    NotFiscal(String),
    UnsupportedModel(String),
    Batch,
    ResponseOnly,
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Unreadable => {
                write!(
                    f,
                    "Não foi possível ler o arquivo.\nVerifique se ele existe e se você tem permissão para abri-lo."
                )
            }
            Self::InUse => {
                write!(f, "O arquivo está sendo usado por outro programa.\nFeche-o nesse programa e tente de novo.")
            }
            Self::TooLarge => write!(f, "Este arquivo é grande demais para um documento fiscal."),
            Self::InvalidXml => write!(f, "O arquivo não é um XML válido ou está incompleto."),
            Self::NotFiscal(root) => {
                write!(
                    f,
                    "Este arquivo não é NF-e, NFC-e, CT-e, MDF-e nem evento desses documentos.\nElemento raiz encontrado: “{root}”."
                )
            }
            Self::UnsupportedModel(model) if model.is_empty() => {
                write!(f, "O documento não informa o modelo (ide/mod).\nO arquivo pode estar incompleto.")
            }
            Self::UnsupportedModel(model) => write!(
                f,
                "Documento fiscal de modelo “{model}” não é suportado.\nO FiscalDoc abre NF-e, NFC-e, CT-e, MDF-e e seus eventos."
            ),
            Self::Batch => write!(
                f,
                "Este arquivo contém um lote com vários documentos.\nAbra o XML de cada documento separadamente."
            ),
            Self::ResponseOnly => write!(
                f,
                "Este arquivo contém somente a resposta da SEFAZ.\nAbra o XML do documento ou do evento a que ela se refere."
            ),
        }
    }
}

impl std::error::Error for OpenError {}

pub fn open(path: &Path, fonts: &Fonts) -> Result<Document, OpenError> {
    parse(&xml::decode(&read(path)?), fonts)
}

pub fn read(path: &Path) -> Result<Vec<u8>, OpenError> {
    let size = std::fs::metadata(path).map_err(read_error)?.len();
    if size > MAX_FILE_SIZE {
        return Err(OpenError::TooLarge);
    }
    std::fs::read(path).map_err(read_error)
}

fn read_error(error: io::Error) -> OpenError {
    match error.raw_os_error() {
        Some(code) if IN_USE_CODES.contains(&code) => OpenError::InUse,
        _ => OpenError::Unreadable,
    }
}

pub fn parse(content: &str, fonts: &Fonts) -> Result<Document, OpenError> {
    let options = ParsingOptions { allow_dtd: !content.contains("<!ENTITY"), ..Default::default() };
    let tree = roxmltree::Document::parse_with_options(without_declaration(content), options)
        .map_err(|_| OpenError::InvalidXml)?;
    let root = Element::new(tree.root_element());
    match render(root, fonts) {
        Err(OpenError::NotFiscal(name)) => render_nested(root, fonts).unwrap_or(Err(OpenError::NotFiscal(name))),
        result => result,
    }
}

fn without_declaration(content: &str) -> &str {
    let content = content.trim_start();
    let declaration = content.strip_prefix("<?xml").filter(|rest| rest.starts_with(char::is_whitespace));
    declaration.and_then(|rest| rest.split_once("?>")).map_or(content, |(_, body)| body)
}

fn render_nested(root: Element, fonts: &Fonts) -> Option<Result<Document, OpenError>> {
    let documents: Vec<Element> = root.descendants().filter(is_document).collect();
    match documents.as_slice() {
        [] => match root.descendants().find(|element| UNSUPPORTED_ELEMENTS.contains(&element.name())) {
            Some(unsupported) => Some(render(unsupported, fonts)),
            None => holds_only_responses(root).then_some(Err(OpenError::ResponseOnly)),
        },
        [document] => match render(document.parent(), fonts) {
            Err(OpenError::NotFiscal(_)) => None,
            result => Some(result),
        },
        _ => Some(Err(OpenError::Batch)),
    }
}

fn is_document(element: &Element) -> bool {
    DOCUMENT_ELEMENTS.contains(&element.name())
        && element.children().any(|child| INFORMATION_ELEMENTS.contains(&child.name()))
}

fn holds_only_responses(root: Element) -> bool {
    let mut outermost =
        root.descendants().filter(|element| is_fiscal(element) && !is_fiscal(&element.parent())).peekable();
    outermost.peek().is_some() && outermost.all(|element| is_response(element.name()))
}

fn is_fiscal(element: &Element) -> bool {
    element.namespace().contains(FISCAL_NAMESPACE) && !element.namespace().contains("/wsdl/")
}

fn is_response(name: &str) -> bool {
    name.starts_with("ret") || name.starts_with("prot")
}

fn render(root: Element, fonts: &Fonts) -> Result<Document, OpenError> {
    if DOCUMENT_ELEMENTS.iter().any(|name| root.all(name).nth(1).is_some()) {
        return Err(OpenError::Batch);
    }

    let invoice = Source::find(root, "NFe", "infNFe", "protNFe");
    if invoice.info.exists() {
        return match invoice.info.text("ide/mod") {
            "55" if invoice.info.text("ide/tpImp") == "6" => Ok(nfce::render(&invoice, fonts)),
            "55" => Ok(danfe::render(&invoice, fonts)),
            "65" => Ok(nfce::render(&invoice, fonts)),
            other => Err(OpenError::UnsupportedModel(excerpt(other))),
        };
    }
    let waybill = Source::find(root, "CTe", "infCte", "protCTe");
    if waybill.info.exists() {
        return match waybill.info.text("ide/mod") {
            "57" => Ok(dacte::render(&waybill, fonts)),
            other => Err(OpenError::UnsupportedModel(excerpt(other))),
        };
    }
    let simplified = Source::find(root, "CTeSimp", "infCte", "protCTe");
    if simplified.info.exists() {
        return Ok(dacte::render(&simplified, fonts));
    }
    let manifest = Source::find(root, "MDFe", "infMDFe", "protMDFe");
    if manifest.info.exists() {
        return Ok(damdfe::render(&manifest, fonts));
    }
    match root.name() {
        "cteOSProc" | "CTeOS" => Err(OpenError::UnsupportedModel("67".to_owned())),
        "GTVeProc" | "GTVe" => Err(OpenError::UnsupportedModel("64".to_owned())),
        name if is_response(name) => Err(OpenError::ResponseOnly),
        name => event::render(root, fonts).ok_or_else(|| OpenError::NotFiscal(excerpt(name))),
    }
}

pub struct Source<'a> {
    pub document: Element<'a>,
    pub info: Element<'a>,
    pub protocol: Element<'a>,
}

impl<'a> Source<'a> {
    fn find(root: Element<'a>, document: &str, info: &str, protocol: &str) -> Self {
        let element = if root.name() == document { root } else { root.at(document) };
        Self { document: element, info: element.at(info), protocol: root.at(protocol).at("infProt") }
    }

    fn is_test(&self) -> bool {
        self.info.text("ide/tpAmb") == "2"
    }

    fn is_denied(&self) -> bool {
        matches!(self.protocol.text("cStat"), "110" | "301" | "302" | "303")
    }

    fn is_cancelled(&self) -> bool {
        matches!(self.protocol.text("cStat"), "101" | "135" | "151" | "155")
    }

    fn has_foreign_protocol(&self) -> bool {
        let own = AccessKey::parse(self.info.attribute("Id"));
        let stated = self.protocol.first_text(&["chNFe", "chCTe", "chMDFe"]);
        !stated.is_empty() && own.is_some_and(|own| own.as_str() != stated)
    }

    fn situation(&self) -> Option<&'static str> {
        if self.has_foreign_protocol() {
            Some("PROTOCOLO DE OUTRO DOCUMENTO")
        } else if self.is_cancelled() {
            Some("DOCUMENTO CANCELADO")
        } else if self.is_denied() {
            Some("USO DENEGADO")
        } else {
            None
        }
    }

    fn offline_emissions(&self) -> &'static [&'static str] {
        match self.info.text("ide/mod") {
            "55" => &["2", "4", "5", "9"],
            "65" => &["4", "9"],
            "58" => &["2"],
            _ => &["2", "4", "5"],
        }
    }

    fn key(&self) -> Option<AccessKey> {
        AccessKey::parse(self.info.attribute("Id"))
            .or_else(|| AccessKey::parse(self.protocol.first_text(&["chNFe", "chCTe", "chMDFe"])))
    }

    fn key_text(&self) -> String {
        match (self.key(), self.info.attribute("Id")) {
            (Some(key), _) => key.grouped(),
            (None, "") => MISSING_KEY.to_owned(),
            (None, id) => id.to_owned(),
        }
    }

    fn notice(&self) -> Option<String> {
        let is_authorized =
            matches!(self.protocol.text("cStat"), "100" | "120" | "150") && !self.protocol.text("nProt").is_empty();
        let awaits_authorization =
            !self.protocol.exists() && self.offline_emissions().contains(&self.info.text("ide/tpEmis"));
        let situation = match self.situation() {
            None if self.is_test() || is_authorized || awaits_authorization => "",
            None => "SEM PROTOCOLO DE AUTORIZAÇÃO",
            Some(situation) => situation,
        };
        let environment = if self.is_test() { TEST_ENVIRONMENT } else { "" };
        let reasons = format::join([environment, situation], " – ");
        (!reasons.is_empty()).then(|| format!("{reasons} – {WITHOUT_VALUE}"))
    }

    fn protocol_text(&self) -> String {
        let number = self.protocol.text("nProt");
        if number.is_empty() {
            return String::new();
        }
        let received = format::date_time_in_zone_of(self.protocol.text("dhRecbto"), self.info.text("ide/dhEmi"));
        format::join([number, &received], " - ")
    }
}

fn excerpt(text: &str) -> String {
    if text.chars().count() <= LONGEST_EXCERPT {
        return text.to_owned();
    }
    text.chars().take(LONGEST_EXCERPT).chain(['…']).collect()
}

fn tax_id_of(person: Element) -> String {
    match person.first_text(&["CNPJ", "CPF"]) {
        "" => person.text("idEstrangeiro").to_owned(),
        id => format::tax_id(id),
    }
}

fn phone_of(address: Element, number: &str) -> String {
    if address.text("UF") == "EX" { number.to_owned() } else { format::phone(number) }
}

fn street_line(address: Element) -> String {
    let street = format::join([address.text("xLgr"), address.text("nro")], ", ");
    format::join([&street, address.text("xCpl")], " - ")
}

fn city_line(address: Element) -> String {
    format::join([address.text("xMun"), address.text("UF")], " - ")
}

fn address_block(address: Element) -> String {
    let postal_code = format::postal_code(address.text("CEP"));
    let postal_code = if postal_code.is_empty() { postal_code } else { format!("CEP:\u{a0}{postal_code}") };
    let phone = phone_of(address, address.text("fone"));
    let phone = if phone.is_empty() { phone } else { format!("Fone: {phone}") };
    let district = format::join([address.text("xBairro"), &postal_code], " - ");
    format::join([&*street_line(address), &district, &city_line(address), &phone], "\n")
}
