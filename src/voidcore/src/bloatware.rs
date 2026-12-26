// idioma: Rust 2021, arquivo: bloatware.rs, runtime: Windows 11, alvo: voidcore
//! Removedor de bloatware: lista pacotes Appx e remove os selecionados.

use crate::job::Reporter;
use crate::sys;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppxPackage {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub package_full_name: String,
    #[serde(default)]
    pub publisher_display_name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub non_removable: bool,
    #[serde(default)]
    pub install_location: String,
}

#[derive(Clone, Debug)]
pub struct BloatItem {
    pub package: AppxPackage,
    pub recommended: bool,
    pub label: String,
}

const KNOWN_BLOAT: [&str; 34] = [
    "Microsoft.BingNews",
    "Microsoft.BingWeather",
    "Microsoft.BingFinance",
    "Microsoft.BingSports",
    "Microsoft.GetHelp",
    "Microsoft.Getstarted",
    "Microsoft.MicrosoftOfficeHub",
    "Microsoft.MicrosoftSolitaireCollection",
    "Microsoft.MicrosoftStickyNotes",
    "Microsoft.People",
    "Microsoft.SkypeApp",
    "Microsoft.WindowsFeedbackHub",
    "Microsoft.WindowsMaps",
    "Microsoft.YourPhone",
    "Microsoft.ZuneMusic",
    "Microsoft.ZuneVideo",
    "Microsoft.XboxApp",
    "Microsoft.XboxGamingOverlay",
    "Microsoft.XboxGameOverlay",
    "Microsoft.XboxIdentityProvider",
    "Microsoft.GamingApp",
    "Microsoft.Todos",
    "Microsoft.PowerAutomateDesktop",
    "Clipchamp.Clipchamp",
    "MicrosoftTeams",
    "MSTeams",
    "Microsoft.MixedReality.Portal",
    "Microsoft.Microsoft3DViewer",
    "Microsoft.WindowsCommunicationsApps",
    "Microsoft.Wallet",
    "Microsoft.OneConnect",
    "Microsoft.NetworkSpeedTest",
    "Microsoft.Print3D",
    "Microsoft.SkypeApp",
];

fn friendly_name(name: &str) -> String {
    let short = name.split('.').next_back().unwrap_or(name);
    short.to_string()
}

pub fn list() -> (Vec<BloatItem>, Vec<String>) {
    let mut errors = Vec::new();
    let script = "Get-AppxPackage -AllUsers | Where-Object { -not $_.IsFramework } | \
        Select-Object Name,PackageFullName,PublisherDisplayName,Version,NonRemovable,InstallLocation | \
        ConvertTo-Json -Compress -Depth 3";
    let mut raw = sys::powershell_json(script);
    if raw.is_none() {
        let fallback = "Get-AppxPackage | Where-Object { -not $_.IsFramework } | \
            Select-Object Name,PackageFullName,PublisherDisplayName,Version,NonRemovable,InstallLocation | \
            ConvertTo-Json -Compress -Depth 3";
        raw = sys::powershell_json(fallback);
        if raw.is_none() {
            errors.push("não foi possível listar pacotes Appx".to_string());
        }
    }
    let Some(text) = raw else {
        return (Vec::new(), errors);
    };

    let packages: Vec<AppxPackage> = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::Value::Array(values)) => values
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
        Ok(value) => serde_json::from_value(value).ok().into_iter().collect(),
        Err(err) => {
            errors.push(format!("JSON inválido do PowerShell: {err}"));
            return (Vec::new(), errors);
        }
    };

    let mut items: Vec<BloatItem> = packages
        .into_iter()
        .filter(|p| !p.name.is_empty())
        .map(|package| {
            let recommended = KNOWN_BLOAT
                .iter()
                .any(|known| package.name.eq_ignore_ascii_case(known))
                && !package.non_removable;
            BloatItem {
                label: friendly_name(&package.name),
                package,
                recommended,
            }
        })
        .collect();

    items.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    (items, errors)
}

fn quote(name: &str) -> String {
    format!("'{}'", name.replace('\'', "''"))
}

#[derive(Clone, Debug, Default)]
pub struct RemovalReport {
    pub removed: usize,
    pub failed: usize,
    pub log: Vec<String>,
}

pub fn remove(names: &[String], reporter: &Reporter) -> RemovalReport {
    let mut report = RemovalReport::default();
    if names.is_empty() {
        return report;
    }
    let total = names.len().max(1);
    for (index, name) in names.iter().enumerate() {
        reporter.step(index, total, format!("Removendo {name}"));
        let script = format!(
            "$ErrorActionPreference='SilentlyContinue'; \
             Get-AppxPackage -AllUsers -Name {quoted} | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue; \
             Get-AppxProvisionedPackage -Online | Where-Object {{ $_.DisplayName -eq {quoted} }} | \
             Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue; \
             $still = Get-AppxPackage -AllUsers -Name {quoted}; \
             if ($still) {{ 'FAILED' }} else {{ 'OK' }}",
            quoted = quote(name)
        );
        match sys::run_powershell(&script) {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                if text.contains("OK") {
                    report.removed += 1;
                    report.log.push(format!("{name}: removido"));
                } else {
                    report.failed += 1;
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    report.log.push(format!(
                        "{name}: falhou{}",
                        if err.is_empty() {
                            String::new()
                        } else {
                            format!(" ({err})")
                        }
                    ));
                }
            }
            Err(err) => {
                report.failed += 1;
                report.log.push(format!("{name}: {err}"));
            }
        }
    }
    reporter.set(1.0, format!("{} removido(s)", report.removed));
    report
}
