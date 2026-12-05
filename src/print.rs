//! Printing: the laid-out pages go to a PDF, which the system's print service prints
//! (CUPS `lp` on Linux and macOS; the PDF viewer's "print" verb on Windows).

use std::path::Path;
use std::process::Command;

/// How to print.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintJob {
    /// Destination (`None` = the system default).
    pub printer: Option<String>,
    pub copies: u32,
    pub collate: bool,
    /// 0 = one side, 1 = both sides flipping on the long edge, 2 = on the short edge.
    pub duplex: u8,
    /// Pages per sheet (1, 2, 4, 6, 9 or 16).
    pub per_sheet: u32,
    pub title: String,
}

impl Default for PrintJob {
    fn default() -> Self {
        PrintJob { printer: None, copies: 1, collate: true, duplex: 0, per_sheet: 1, title: String::new() }
    }
}

/// The printers the system knows, and the default one.
pub fn printers() -> (Vec<String>, Option<String>) {
    if cfg!(windows) {
        let out = Command::new("powershell").args(["-NoProfile", "-Command", "Get-Printer | Select-Object -ExpandProperty Name"]).output();
        let list: Vec<String> = out.ok().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default();
        let def = Command::new("powershell")
            .args(["-NoProfile", "-Command", "(Get-CimInstance Win32_Printer | Where-Object Default).Name"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        return (list, def);
    }
    let list: Vec<String> = Command::new("lpstat")
        .arg("-e")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default();
    let def = Command::new("lpstat")
        .arg("-d")
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).rsplit_once(':').map(|(_, n)| n.trim().to_string()))
        .filter(|n| !n.is_empty() && !n.contains(' '));
    (list, def)
}

/// Page numbers as typed in Word ("1-3, 5, 8-") → page indices (0-based), in order.
pub fn parse_range(s: &str, total: usize) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for part in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let num = |t: &str| -> Result<usize, String> {
            let t = t.trim();
            let n: usize = t.parse().map_err(|_| format!("“{t}” isn't a page number"))?;
            if n == 0 || n > total {
                return Err(format!("There's no page {n} (the document has {total})"));
            }
            Ok(n)
        };
        match part.split_once('-') {
            Some((a, b)) => {
                let a = if a.trim().is_empty() { 1 } else { num(a)? };
                let b = if b.trim().is_empty() { total } else { num(b)? };
                if a <= b {
                    out.extend(a - 1..b);
                } else {
                    out.extend((b - 1..a).rev());
                }
            }
            None => out.push(num(part)? - 1),
        }
    }
    if out.is_empty() {
        return Err("Type the pages to print, such as 1-3, 5".into());
    }
    Ok(out)
}

/// The command that prints `pdf` (shown to the user when something goes wrong).
pub fn command(pdf: &Path, job: &PrintJob) -> Command {
    if cfg!(windows) {
        let mut c = Command::new("powershell");
        let printer = job.printer.as_deref().map(|p| format!(" -ArgumentList '{}'", p.replace('\'', "''"))).unwrap_or_default();
        let verb = if job.printer.is_some() { "PrintTo" } else { "Print" };
        let file = pdf.display().to_string().replace('\'', "''");
        let one = format!("Start-Process -FilePath '{file}' -Verb {verb}{printer} -Wait");
        let script = std::iter::repeat_n(one, job.copies.max(1) as usize).collect::<Vec<_>>().join("; ");
        c.args(["-NoProfile", "-Command", &script]);
        return c;
    }
    let mut c = Command::new("lp");
    if let Some(p) = &job.printer {
        c.args(["-d", p]);
    }
    c.args(["-n", &job.copies.max(1).to_string()]);
    if job.copies > 1 {
        c.args(["-o", if job.collate { "collate=true" } else { "collate=false" }]);
    }
    c.args(["-o", ["sides=one-sided", "sides=two-sided-long-edge", "sides=two-sided-short-edge"][job.duplex.min(2) as usize]]);
    if job.per_sheet > 1 {
        c.args(["-o", &format!("number-up={}", job.per_sheet)]);
    }
    if !job.title.is_empty() {
        c.args(["-t", &job.title]);
    }
    c.arg("--").arg(pdf);
    c
}

/// Print a PDF file. Returns the print service's answer (CUPS: "request id is …").
pub fn print_pdf(pdf: &Path, job: &PrintJob) -> Result<String, String> {
    let out = command(pdf, job).output().map_err(|e| {
        if cfg!(windows) { format!("Couldn't start PowerShell to print: {e}") } else { format!("Couldn't start the print command (lp): {e}. Is CUPS installed?") }
    })?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim().to_string();
    if out.status.success() { Ok(text) } else { Err(if text.is_empty() { format!("The print command failed ({})", out.status) } else { text }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("1-3, 5", 9).unwrap(), vec![0, 1, 2, 4]);
        assert_eq!(parse_range("8-", 9).unwrap(), vec![7, 8]);
        assert_eq!(parse_range("-2", 9).unwrap(), vec![0, 1]);
        assert_eq!(parse_range("3-1", 9).unwrap(), vec![2, 1, 0]);
        assert!(parse_range("10", 9).is_err());
        assert!(parse_range("x", 9).is_err());
        assert!(parse_range(" ", 9).is_err());
    }

    #[test]
    fn lp_arguments() {
        let job = PrintJob { printer: Some("Office".into()), copies: 2, collate: false, duplex: 1, per_sheet: 2, title: "Doc".into() };
        let c = command(Path::new("/tmp/a.pdf"), &job);
        if !cfg!(windows) {
            let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().to_string()).collect();
            assert_eq!(args, ["-d", "Office", "-n", "2", "-o", "collate=false", "-o", "sides=two-sided-long-edge", "-o", "number-up=2", "-t", "Doc", "--", "/tmp/a.pdf"]);
        }
    }
}
