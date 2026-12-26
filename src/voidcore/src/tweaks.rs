// idioma: Rust 2021, arquivo: tweaks.rs, runtime: Windows 11, alvo: voidcore
//! Ajustes de sistema traduzidos do Win11Debloat e do otm.bat: registro, serviços,
//! tarefas agendadas e comandos. Todo valor original é gravado antes da escrita, e o
//! revert devolve exatamente o que estava lá — inclusive valor ausente.

use crate::sys::{self, Hive, RegValue};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemGroup {
    Privacy,
    Ai,
    StartSearch,
    Taskbar,
    Appearance,
    Explorer,
    Gaming,
    MultiTasking,
    System,
    Update,
    Performance,
    Network,
}

impl SystemGroup {
    pub fn label(self) -> &'static str {
        match self {
            SystemGroup::Privacy => "Privacidade e sugestões",
            SystemGroup::Ai => "Recursos de IA",
            SystemGroup::StartSearch => "Menu Iniciar e busca",
            SystemGroup::Taskbar => "Barra de tarefas",
            SystemGroup::Appearance => "Aparência",
            SystemGroup::Explorer => "Explorador de arquivos",
            SystemGroup::Gaming => "Jogos",
            SystemGroup::MultiTasking => "Multitarefa",
            SystemGroup::System => "Sistema",
            SystemGroup::Update => "Windows Update",
            SystemGroup::Performance => "Desempenho e serviços",
            SystemGroup::Network => "Rede",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    Dword,
    String,
    Binary,
}

#[derive(Clone, Debug)]
pub struct RegWrite {
    pub hive: Hive,
    pub key: &'static str,
    pub value: &'static str,
    pub kind: ValueKind,
    pub dword: u32,
    pub text: &'static str,
    pub bytes: &'static [u8],
}

impl RegWrite {
    pub fn target(&self) -> RegValue {
        RegValue {
            kind: match self.kind {
                ValueKind::Dword => 4,
                ValueKind::String => 1,
                ValueKind::Binary => 3,
            },
            data: match self.kind {
                ValueKind::Dword => self.dword.to_le_bytes().to_vec(),
                ValueKind::String => self
                    .text
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .flat_map(|unit| unit.to_le_bytes())
                    .collect(),
                ValueKind::Binary => self.bytes.to_vec(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ServiceWrite {
    pub name: &'static str,
    pub start: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub undo_program: &'static str,
    pub undo_args: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct TweakItem {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub group: SystemGroup,
    pub regs: Vec<RegWrite>,
    pub services: Vec<ServiceWrite>,
    pub tasks: Vec<&'static str>,
    pub commands: Vec<CommandSpec>,
}

impl TweakItem {
    pub fn requires_admin(&self) -> bool {
        self.regs.iter().any(|r| r.hive != Hive::CurrentUser)
            || !self.services.is_empty()
            || !self.tasks.is_empty()
            || !self.commands.is_empty()
    }

    pub fn touches_command_line(&self) -> bool {
        !self.commands.is_empty()
    }
}

// ---------------------------------------------------------------- construtores

fn regh(key: &'static str, value: &'static str, dword: u32) -> RegWrite {
    RegWrite {
        hive: Hive::CurrentUser,
        key,
        value,
        kind: ValueKind::Dword,
        dword,
        text: "",
        bytes: &[],
    }
}

fn regs(key: &'static str, value: &'static str, text: &'static str) -> RegWrite {
    RegWrite {
        hive: Hive::CurrentUser,
        key,
        value,
        kind: ValueKind::String,
        dword: 0,
        text,
        bytes: &[],
    }
}

fn regs_lm(key: &'static str, value: &'static str, text: &'static str) -> RegWrite {
    RegWrite {
        hive: Hive::LocalMachine,
        key,
        value,
        kind: ValueKind::String,
        dword: 0,
        text,
        bytes: &[],
    }
}

fn regm(key: &'static str, value: &'static str, dword: u32) -> RegWrite {
    RegWrite {
        hive: Hive::LocalMachine,
        key,
        value,
        kind: ValueKind::Dword,
        dword,
        text: "",
        bytes: &[],
    }
}

fn regbin(key: &'static str, value: &'static str, bytes: &'static [u8]) -> RegWrite {
    RegWrite {
        hive: Hive::CurrentUser,
        key,
        value,
        kind: ValueKind::Binary,
        dword: 0,
        text: "",
        bytes,
    }
}

fn regkey(key: &'static str) -> RegWrite {
    RegWrite {
        hive: Hive::CurrentUser,
        key,
        value: "",
        kind: ValueKind::String,
        dword: 0,
        text: "",
        bytes: &[],
    }
}

fn svc(name: &'static str, start: u32) -> ServiceWrite {
    ServiceWrite { name, start }
}

fn cmd(
    program: &'static str,
    args: &'static [&'static str],
    undo_program: &'static str,
    undo_args: &'static [&'static str],
) -> CommandSpec {
    CommandSpec {
        program,
        args,
        undo_program,
        undo_args,
    }
}

fn item(
    id: &'static str,
    name: &'static str,
    detail: &'static str,
    group: SystemGroup,
    regs: Vec<RegWrite>,
) -> TweakItem {
    TweakItem {
        id,
        name,
        detail,
        group,
        regs,
        services: Vec::new(),
        tasks: Vec::new(),
        commands: Vec::new(),
    }
}

fn with_services(mut item: TweakItem, services: Vec<ServiceWrite>) -> TweakItem {
    item.services = services;
    item
}

fn with_tasks(mut item: TweakItem, tasks: Vec<&'static str>) -> TweakItem {
    item.tasks = tasks;
    item
}

fn with_commands(mut item: TweakItem, commands: Vec<CommandSpec>) -> TweakItem {
    item.commands = commands;
    item
}

// ---------------------------------------------------------------- catálogo

const CDM: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager";
const ADV: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";
const WINAI: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsAI";
const WINAI_CU: &str = "Software\\Policies\\Microsoft\\Windows\\WindowsAI";
const EDGE: &str = "SOFTWARE\\Policies\\Microsoft\\Edge";
const POL_EXPLORER_CU: &str = "Software\\Policies\\Microsoft\\Windows\\Explorer";

pub fn catalog() -> Vec<TweakItem> {
    let mut list = Vec::new();

    // ---- privacidade e sugestões
    list.push(item(
        "telemetry_full",
        "Telemetria, rastreio e anúncios",
        "Nível mínimo de diagnóstico, ID de publicidade, histórico de execução, coleta de escrita e pedidos de feedback",
        SystemGroup::Privacy,
        vec![
            RegWrite {
                hive: Hive::LocalMachine,
                key: "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\DataCollection",
                value: "AllowTelemetry",
                kind: ValueKind::Dword,
                dword: 0,
                text: "",
                bytes: &[],
            },
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
                "Enabled",
                0,
            ),
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Privacy",
                "TailoredExperiencesWithDiagnosticDataEnabled",
                0,
            ),
            regh(
                "Software\\Microsoft\\Speech_OneCore\\Settings\\OnlineSpeechPrivacy",
                "HasAccepted",
                0,
            ),
            regh("Software\\Microsoft\\Input\\TIPC", "Enabled", 0),
            regh(
                "Software\\Microsoft\\InputPersonalization",
                "RestrictImplicitInkCollection",
                1,
            ),
            regh(
                "Software\\Microsoft\\InputPersonalization",
                "RestrictImplicitTextCollection",
                1,
            ),
            regh(
                "Software\\Microsoft\\InputPersonalization\\TrainedDataStore",
                "HarvestContacts",
                0,
            ),
            regh(
                "Software\\Microsoft\\Personalization\\Settings",
                "AcceptedPrivacyPolicy",
                0,
            ),
            regh(ADV, "Start_TrackProgs", 0),
            regm(
                "SOFTWARE\\Policies\\Microsoft\\Windows\\System",
                "PublishUserActivities",
                0,
            ),
            regh("Software\\Microsoft\\Siuf\\Rules", "NumberOfSIUFInPeriod", 0),
        ],
    ));

    list.push(item(
        "suggestions",
        "Dicas, sugestões e apps promovidos",
        "Cartões do Iniciar, sugestões do Windows, apps instalados silenciosamente e avisos de conta",
        SystemGroup::Privacy,
        vec![
            regh(CDM, "SubscribedContent-310093Enabled", 0),
            regh(CDM, "SubscribedContent-338388Enabled", 0),
            regh(CDM, "SystemPaneSuggestionsEnabled", 0),
            regh(CDM, "SubscribedContent-338389Enabled", 0),
            regh(CDM, "SubscribedContent-338393Enabled", 0),
            regh(CDM, "SubscribedContent-353694Enabled", 0),
            regh(CDM, "SubscribedContent-353696Enabled", 0),
            regh(CDM, "SubscribedContent-353698Enabled", 0),
            regh(CDM, "SoftLandingEnabled", 0),
            regh(CDM, "SilentInstalledAppsEnabled", 0),
            regh(ADV, "Start_IrisRecommendations", 0),
            regh(ADV, "ShowSyncProviderNotifications", 0),
            regh(ADV, "Start_AccountNotifications", 0),
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\SystemSettings\\AccountNotifications",
                "EnableAccountNotifications",
                0,
            ),
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\UserProfileEngagement",
                "ScoobeSystemSettingEnabled",
                0,
            ),
            regh("Software\\Microsoft\\Windows\\CurrentVersion\\Mobility", "OptedIn", 0),
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Windows.SystemToast.Suggested",
                "Enabled",
                0,
            ),
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Windows.SystemToast.BackupReminder",
                "Enabled",
                0,
            ),
        ],
    ));

    list.push(item(
        "notifications",
        "Notificações do sistema",
        "Desliga os avisos nativos do Windows e dos apps que usam o central de notificações",
        SystemGroup::Privacy,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications",
            "ToastEnabled",
            0,
        )],
    ));

    list.push(item(
        "location",
        "Localização do sistema",
        "Política que nega o acesso à localização para o sistema e para os apps",
        SystemGroup::Privacy,
        vec![regm(
            "SOFTWARE\\Policies\\Microsoft\\Windows\\LocationAndSensors",
            "DisableLocation",
            1,
        )],
    ));

    list.push(item(
        "find_my_device",
        "Localizar meu dispositivo",
        "Impede o envio periódico da localização do aparelho para a Microsoft",
        SystemGroup::Privacy,
        vec![regm(
            "SOFTWARE\\Policies\\Microsoft\\FindMyDevice",
            "AllowFindMyDevice",
            0,
        )],
    ));

    list.push(item(
        "lockscreen_tips",
        "Dicas na tela de bloqueio",
        "Remove curiosidades, dicas e imagem promocional da tela de bloqueio",
        SystemGroup::Privacy,
        vec![
            regh(CDM, "SubscribedContent-338387Enabled", 0),
            regh(CDM, "RotatingLockScreenOverlayEnabled", 0),
        ],
    ));

    list.push(item(
        "edge_ads",
        "Anúncios e feed no Edge",
        "Desliga painel de notícias, sugestões, comparação de preços e recomendações do Edge",
        SystemGroup::Privacy,
        vec![
            regm(EDGE, "NewTabPageContentEnabled", 0),
            regm(EDGE, "NewTabPageHideDefaultTopSites", 1),
            regm(EDGE, "EdgeShoppingAssistantEnabled", 0),
            regm(EDGE, "TabServicesEnabled", 0),
            regm(EDGE, "AlternateErrorPagesEnabled", 0),
            regm(EDGE, "UserFeedbackAllowed", 0),
            regm(EDGE, "ShowRecommendationsEnabled", 0),
            regm(EDGE, "WalletDonationEnabled", 0),
            regm(EDGE, "SpotlightExperiencesAndRecommendationsEnabled", 0),
            regm(EDGE, "ShowAcrobatSubscriptionButton", 0),
        ],
    ));

    list.push(item(
        "settings_365_ads",
        "Anúncios do Microsoft 365 em Configurações",
        "Remove os cartões promocionais de assinatura na página inicial do app Configurações",
        SystemGroup::Privacy,
        vec![regm(
            "SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent",
            "DisableConsumerAccountStateContent",
            1,
        )],
    ));

    // ---- IA
    list.push(item(
        "copilot",
        "Microsoft Copilot",
        "Remove o botão do Copilot do shell e bloqueia o assistente por política",
        SystemGroup::Ai,
        vec![
            regh(ADV, "ShowCopilotButton", 0),
            regh(
                "Software\\Policies\\Microsoft\\Windows\\WindowsCopilot",
                "TurnOffWindowsCopilot",
                1,
            ),
            regm(
                "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsCopilot",
                "TurnOffWindowsCopilot",
                1,
            ),
        ],
    ));

    list.push(item(
        "recall",
        "Recall (histórico de IA)",
        "Bloqueia a captura de snapshots da tela e o salvamento do histórico visual",
        SystemGroup::Ai,
        vec![
            regh(WINAI_CU, "DisableAIDataAnalysis", 1),
            regm(WINAI, "DisableAIDataAnalysis", 1),
            regm(WINAI, "AllowRecallEnablement", 0),
            regm(WINAI, "TurnOffSavingSnapshots", 1),
        ],
    ));

    list.push(item(
        "click_to_do",
        "Click to Do",
        "Desliga as ações de IA sobre texto e imagem na tela",
        SystemGroup::Ai,
        vec![
            regh(WINAI_CU, "DisableClickToDo", 1),
            regm(WINAI, "DisableClickToDo", 1),
        ],
    ));

    list.push(with_services(
        item(
            "ai_service",
            "Serviço de IA do Windows",
            "Coloca o WSAIFabricSvc em inicialização manual para não subir com o boot",
            SystemGroup::Ai,
            vec![],
        ),
        vec![svc("WSAIFabricSvc", 3)],
    ));

    list.push(item(
        "edge_ai",
        "IA no Microsoft Edge",
        "Desliga Copilot, barra lateral, busca com IA e compartilhamento inteligente no Edge",
        SystemGroup::Ai,
        vec![
            regm(EDGE, "CopilotCDPPageContext", 0),
            regm(EDGE, "CopilotPageContext", 0),
            regm(EDGE, "HubsSidebarEnabled", 0),
            regm(EDGE, "Microsoft365CopilotChatIconEnabled", 0),
            regm(EDGE, "EdgeEntraCopilotPageContext", 0),
            regm(EDGE, "EdgeHistoryAISearchEnabled", 0),
            regm(EDGE, "ComposeInlineEnabled", 0),
            regm(EDGE, "GenAILocalFoundationalModelSettings", 1),
            regm(EDGE, "NewTabPageBingChatEnabled", 0),
        ],
    ));

    list.push(item(
        "paint_ai",
        "IA no Paint",
        "Desliga Cocreator, preenchimento generativo, apagar objeto e remover fundo",
        SystemGroup::Ai,
        vec![
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Paint",
                "DisableCocreator",
                1,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Paint",
                "DisableGenerativeFill",
                1,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Paint",
                "DisableImageCreator",
                1,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Paint",
                "DisableGenerativeErase",
                1,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Paint",
                "DisableRemoveBackground",
                1,
            ),
        ],
    ));

    list.push(item(
        "notepad_ai",
        "IA no Notepad",
        "Remove as sugestões de escrita geradas por IA no Bloco de Notas",
        SystemGroup::Ai,
        vec![regm(
            "SOFTWARE\\Policies\\WindowsNotepad",
            "DisableAIFeatures",
            1,
        )],
    ));

    list.push(item(
        "chrome_ai",
        "IA no Google Chrome",
        "Desliga Gemini, histórico com IA, temas gerados e preenchimento preditivo no Chrome",
        SystemGroup::Ai,
        vec![
            regm("SOFTWARE\\Policies\\Google\\Chrome", "AIModeSettings", 1),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "AutofillPredictionSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "ChromeSuggestionsSettings", 1),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "CreateThemesSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "DevToolsGenAiSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "FindAndFillWithGeminiSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "GeminiSettings", 1),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "GeminiSparkSettings", 1),
            regm(
                "SOFTWARE\\Policies\\Google\\Chrome",
                "GenAILocalFoundationalModelSettings",
                1,
            ),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "HelpMeWriteSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "HistorySearchSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "SearchContentSharingSettings", 1),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "SmartTabSharingSettings", 1),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "TabCompareSettings", 2),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "ThirdPartyAiChatSettings", 1),
            regm("SOFTWARE\\Policies\\Google\\Chrome", "VoiceTypingSettings", 2),
        ],
    ));

    // ---- menu Iniciar e busca
    // Os tweaks que escondiam "Todos os apps", "Recomendados" e a busca
    // (NoStartMenuMorePrograms, HideRecommendedSection, DisableSearchBoxSuggestions)
    // foram removidos: eles fazem os atalhos da pasta Start Menu desaparecerem
    // do menu sem apagar os arquivos. A busca do Windows permanece intacta.

    list.push(item(
        "phone_link_start",
        "Vínculo do celular no Iniciar",
        "Remove o painel do Phone Link na página inicial do menu Iniciar",
        SystemGroup::StartSearch,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Start\\Companions\\Microsoft.YourPhone_8wekyb3d8bbwe",
            "IsEnabled",
            0,
        )],
    ));

    // ---- barra de tarefas
    list.push(item(
        "taskbar_left",
        "Barra de tarefas à esquerda",
        "Move os botões do centro para a esquerda, como no Windows 10",
        SystemGroup::Taskbar,
        vec![regh(ADV, "TaskbarAl", 0)],
    ));

    list.push(item(
        "taskbar_never_combine",
        "Nunca agrupar botões",
        "Mostra o rótulo de cada janela em vez de agrupar por aplicativo",
        SystemGroup::Taskbar,
        vec![regh(ADV, "TaskbarGlomLevel", 2)],
    ));

    list.push(item(
        "hide_search_taskbar",
        "Ícone de busca na barra",
        "Remove a caixa de pesquisa da barra de tarefas",
        SystemGroup::Taskbar,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Search",
            "SearchboxTaskbarMode",
            0,
        )],
    ));

    list.push(item(
        "hide_taskview",
        "Botão de visão de tarefas",
        "Remove o botão que lista janelas e áreas de trabalho virtuais",
        SystemGroup::Taskbar,
        vec![regh(ADV, "ShowTaskViewButton", 0)],
    ));

    list.push(item(
        "hide_chat",
        "Ícone do Chat (Meet Now)",
        "Remove o ícone de conversas da barra de tarefas",
        SystemGroup::Taskbar,
        vec![
            regh(ADV, "TaskbarMn", 0),
            regh(POL_EXPLORER_CU, "HideSCAMeetNow", 1),
        ],
    ));

    list.push(item(
        "end_task",
        "Encerrar tarefa no menu de contexto",
        "Adiciona 'Encerrar tarefa' ao clicar com o botão direito em um app da barra",
        SystemGroup::Taskbar,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\TaskbarDeveloperSettings",
            "TaskbarEndTask",
            1,
        )],
    ));

    list.push(item(
        "last_active_click",
        "Último clique ativo",
        "Clicar no app da barra volta para a última janela usada em vez de abrir a prévia",
        SystemGroup::Taskbar,
        vec![regh(ADV, "LastActiveClick", 1)],
    ));

    // ---- aparência
    list.push(item(
        "dark_mode",
        "Tema escuro no sistema e nos apps",
        "Aplica o modo escuro em janelas, menus e aplicativos",
        SystemGroup::Appearance,
        vec![
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                "AppsUseLightTheme",
                0,
            ),
            regh(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                "SystemUsesLightTheme",
                0,
            ),
        ],
    ));

    list.push(item(
        "transparency",
        "Efeitos de transparência",
        "Desliga o desfoque e a transparência do menu Iniciar e da barra de tarefas",
        SystemGroup::Appearance,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
            "EnableTransparency",
            0,
        )],
    ));

    list.push(item(
        "animations",
        "Animações e efeitos visuais",
        "Aplica o perfil de resposta rápida do Windows, sem animação de janelas",
        SystemGroup::Appearance,
        vec![regbin(
            "Control Panel\\Desktop",
            "UserPreferencesMask",
            &[0x90, 0x12, 0x07, 0x80, 0x10, 0x00, 0x00, 0x00],
        )],
    ));

    list.push(item(
        "spotlight_off",
        "Destaques na área de trabalho",
        "Desliga o papel de parede rotativo com conteúdo da Microsoft",
        SystemGroup::Appearance,
        vec![regh(
            "Software\\Policies\\Microsoft\\Windows\\CloudContent",
            "DisableSpotlightCollectionOnDesktop",
            1,
        )],
    ));

    // ---- explorador
    list.push(item(
        "ext_known_files",
        "Extensão de arquivos conhecidos",
        "Mostra .exe, .pdf e o resto em vez de esconder a extensão",
        SystemGroup::Explorer,
        vec![regh(ADV, "HideFileExt", 0)],
    ));

    list.push(item(
        "hidden_files",
        "Arquivos e pastas ocultos",
        "Mostra itens com atributo oculto e unidades de sistema",
        SystemGroup::Explorer,
        vec![regh(ADV, "Hidden", 1)],
    ));

    list.push(item(
        "open_this_pc",
        "Abrir o Explorador em 'Este PC'",
        "Troca a página inicial do Explorador de Início para Este PC",
        SystemGroup::Explorer,
        vec![regh(ADV, "LaunchTo", 1)],
    ));

    list.push(item(
        "hide_home_nav",
        "Início no painel de navegação",
        "Remove a entrada 'Início' da lateral do Explorador",
        SystemGroup::Explorer,
        vec![
            regh(
                "Software\\Classes\\CLSID\\{f874310e-b6b7-47dc-bc84-b9e6b38f5903}",
                "System.IsPinnedToNameSpaceTree",
                0,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\NavPane\\ShowHome",
                "CheckedValue",
                1,
            ),
        ],
    ));

    list.push(item(
        "hide_gallery_nav",
        "Galeria no painel de navegação",
        "Remove a entrada 'Galeria' da lateral do Explorador",
        SystemGroup::Explorer,
        vec![
            regh(
                "Software\\Classes\\CLSID\\{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}",
                "System.IsPinnedToNameSpaceTree",
                0,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\NavPane\\ShowGallery",
                "CheckedValue",
                1,
            ),
        ],
    ));

    list.push(item(
        "hide_onedrive_nav",
        "OneDrive no painel de navegação",
        "Remove a entrada do OneDrive da lateral do Explorador",
        SystemGroup::Explorer,
        vec![
            regh(
                "Software\\Classes\\CLSID\\{018D5C66-4533-4307-9B53-224DE2ED1FE6}",
                "System.IsPinnedToNameSpaceTree",
                0,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\NavPane\\ShowOneDrive",
                "CheckedValue",
                1,
            ),
        ],
    ));

    list.push(item(
        "classic_context_menu",
        "Menu de contexto clássico",
        "Restaura o menu completo do Windows 10 sem o 'Mostrar mais opções'",
        SystemGroup::Explorer,
        vec![regkey(
            "Software\\Classes\\CLSID\\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\\InprocServer32",
        )],
    ));

    list.push(item(
        "drive_letters_first",
        "Letra da unidade antes do rótulo",
        "Inverte a ordem para 'C: Sistema' em vez de 'Sistema (C:)'",
        SystemGroup::Explorer,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer",
            "ShowDriveLettersFirst",
            4,
        )],
    ));

    // ---- jogos
    list.push(item(
        "dvr_off",
        "Gravação do Xbox (Game DVR)",
        "Desliga a captura em segundo plano que consome CPU e GPU em jogos",
        SystemGroup::Gaming,
        vec![
            regh("System\\GameConfigStore", "GameDVR_Enabled", 0),
            regh(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\GameDVR",
                "AppCaptureEnabled",
                0,
            ),
            regm(
                "SOFTWARE\\Policies\\Microsoft\\Windows\\GameDVR",
                "AllowGameDVR",
                0,
            ),
        ],
    ));

    list.push(item(
        "gamebar_integration",
        "Integração do Game Bar",
        "Impede o popup do Game Bar ao abrir jogos ou conectar controle",
        SystemGroup::Gaming,
        vec![regh(
            "SOFTWARE\\Microsoft\\GameBar",
            "UseNexusForGameBarEnabled",
            0,
        )],
    ));

    // ---- multitarefa
    list.push(item(
        "snap_assist",
        "Sugestões ao encaixar janelas",
        "Remove a lista de apps sugeridos quando uma janela é encaixada",
        SystemGroup::MultiTasking,
        vec![regh(ADV, "SnapAssist", 0)],
    ));

    list.push(item(
        "snap_layouts",
        "Layouts de encaixe",
        "Remove o painel de layouts ao passar o mouse no botão maximizar",
        SystemGroup::MultiTasking,
        vec![
            regh(ADV, "EnableSnapBar", 0),
            regh(ADV, "EnableSnapAssistFlyout", 0),
        ],
    ));

    list.push(item(
        "snapping_off",
        "Encaixe de janelas",
        "Desliga o encaixe automático nas bordas e cantos da tela",
        SystemGroup::MultiTasking,
        vec![regs("Control Panel\\Desktop", "WindowArrangementActive", "0")],
    ));

    list.push(item(
        "alttab_tabs",
        "Abas de apps no Alt+Tab",
        "Mostra apenas janelas no Alt+Tab, sem as abas dos navegadores",
        SystemGroup::MultiTasking,
        vec![regh(ADV, "MultiTaskingAltTabFilter", 3)],
    ));

    // ---- sistema
    list.push(item(
        "storage_sense_off",
        "Sensor de Armazenamento",
        "Desliga a limpeza automática que apaga temporários e esvazia a lixeira sozinha",
        SystemGroup::System,
        vec![regh(
            "Software\\Microsoft\\Windows\\CurrentVersion\\StorageSense\\Parameters\\StoragePolicy",
            "01",
            0,
        )],
    ));

    list.push(item(
        "fast_startup_off",
        "Inicialização rápida",
        "Desliga o hiberboot — o desligamento passa a ser completo, sem imagem salva",
        SystemGroup::System,
        vec![regm(
            "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power",
            "HiberbootEnabled",
            0,
        )],
    ));

    list.push(item(
        "bitlocker_auto_off",
        "BitLocker automático",
        "Impede a criptografia automática de dispositivos novos (unidades já cifradas continuam)",
        SystemGroup::System,
        vec![regm(
            "SYSTEM\\CurrentControlSet\\Control\\BitLocker",
            "PreventDeviceEncryption",
            1,
        )],
    ));

    list.push(item(
        "modern_standby_net",
        "Rede no modo de espera moderno",
        "Corta a conectividade de rede durante o standby para poupar bateria",
        SystemGroup::System,
        vec![
            regm(
                "SOFTWARE\\Policies\\Microsoft\\Power\\PowerSettings\\f15576e8-98b7-4186-b944-eafa664402d9",
                "ACSettingIndex",
                0,
            ),
            regm(
                "SOFTWARE\\Policies\\Microsoft\\Power\\PowerSettings\\f15576e8-98b7-4186-b944-eafa664402d9",
                "DCSettingIndex",
                0,
            ),
        ],
    ));

    list.push(item(
        "mouse_accel",
        "Aceleração do mouse",
        "Desliga a precisão aprimorada para o movimento ficar linear",
        SystemGroup::System,
        vec![
            regs("Control Panel\\Mouse", "MouseSpeed", "0"),
            regs("Control Panel\\Mouse", "MouseThreshold1", "0"),
            regs("Control Panel\\Mouse", "MouseThreshold2", "0"),
        ],
    ));

    list.push(item(
        "sticky_keys",
        "Atalho das Teclas de Aderência",
        "Impede a janela das teclas de aderência ao apertar Shift cinco vezes",
        SystemGroup::System,
        vec![regs("Control Panel\\Accessibility\\StickyKeys", "Flags", "506")],
    ));

    list.push(item(
        "settings_home_hidden",
        "Página inicial do app Configurações",
        "Esconde a página 'Início' e suas recomendações, abrindo direto nas categorias",
        SystemGroup::System,
        vec![regs_lm(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer",
            "SettingsPageVisibility",
            "hide:home",
        )],
    ));

    // ---- Windows Update
    list.push(item(
        "update_asap_off",
        "Atualizações antecipadas",
        "Desliga o recebimento de novidades do Windows assim que ficam disponíveis",
        SystemGroup::Update,
        vec![regm(
            "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings",
            "IsContinuousInnovationOptedIn",
            0,
        )],
    ));

    list.push(item(
        "no_auto_reboot",
        "Reinício automático após atualização",
        "Impede o Windows de reiniciar sozinho com sessão aberta",
        SystemGroup::Update,
        vec![regm(
            "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU",
            "NoAutoRebootWithLoggedOnUsers",
            1,
        )],
    ));

    list.push(item(
        "no_driver_updates",
        "Drivers pelo Windows Update",
        "Bloqueia a instalação de drivers genéricos pelo Windows Update",
        SystemGroup::Update,
        vec![
            regm(
                "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate",
                1,
            ),
            regm(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DriverSearching",
                "SearchOrderConfig",
                3,
            ),
            regm(
                "SOFTWARE\\Microsoft\\WindowsUpdate\\UpdatePolicy\\PolicyState",
                "ExcludeWUDrivers",
                1,
            ),
        ],
    ));

    list.push(item(
        "delivery_optimization",
        "Entrega Otimizada",
        "Impede o compartilhamento de atualizações baixadas com outras máquinas",
        SystemGroup::Update,
        vec![regm(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DeliveryOptimization\\Config",
            "DODownloadMode",
            0,
        )],
    ));

    list.push(item(
        "device_meta",
        "Apps de fabricante automáticos",
        "Impede o download automático de apps de acompanhamento de dispositivos",
        SystemGroup::Update,
        vec![regm(
            "SOFTWARE\\Policies\\Microsoft\\Windows\\Device Metadata",
            "PreventDeviceMetadataFromNetwork",
            1,
        )],
    ));

    // ---- desempenho e serviços
    // O tweak que desativava o WSearch foi removido: sem o indexador, os
    // atalhos adicionados recentemente não aparecem em "Todos os apps".

    list.push(with_services(
        item(
            "wer_service",
            "Relatório de erros do Windows",
            "Desativa o WerSvc e bloqueia por política o envio de relatórios de falha",
            SystemGroup::Performance,
            vec![regm(
                "SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Error Reporting",
                "Disabled",
                1,
            )],
        ),
        vec![svc("WerSvc", 4)],
    ));

    list.push(with_services(
        item(
            "sysmain_service",
            "SysMain (Superfetch)",
            "Desativa a pré-leitura de páginas — rende em SSD, custa em HD mecânico",
            SystemGroup::Performance,
            vec![],
        ),
        vec![svc("SysMain", 4)],
    ));

    list.push(with_services(
        item(
            "hardware_diagnostics",
            "Diagnóstico de hardware",
            "Desativa WdiServiceHost e WdiSystemHost, que coletam telemetria de dispositivos",
            SystemGroup::Performance,
            vec![],
        ),
        vec![svc("WdiServiceHost", 4), svc("WdiSystemHost", 4)],
    ));

    list.push(with_services(
        item(
            "nvidia_telemetry",
            "Telemetria NVIDIA",
            "Desativa o NvTelemetryContainer do driver GeForce",
            SystemGroup::Performance,
            vec![],
        ),
        vec![svc("NvTelemetryContainer", 4)],
    ));

    list.push(with_services(
        item(
            "amd_telemetry",
            "Telemetria AMD",
            "Desativa o AMD Crash Defender e o serviço de relatórios da AMD",
            SystemGroup::Performance,
            vec![],
        ),
        vec![
            svc("AMD Crash Defender Service", 4),
            svc("AMD WerService", 4),
        ],
    ));

    list.push(item(
        "cpu_priority",
        "Prioridade de primeiro plano",
        "Dá mais tempo de CPU para a janela ativa (Win32PrioritySeparation 38)",
        SystemGroup::Performance,
        vec![regm(
            "SYSTEM\\CurrentControlSet\\Control\\PriorityControl",
            "Win32PrioritySeparation",
            38,
        )],
    ));

    list.push(item(
        "system_responsiveness",
        "Reserva de CPU para segundo plano",
        "Zera a reserva de 20% do agendador para tarefas de fundo",
        SystemGroup::Performance,
        vec![regm(
            "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile",
            "SystemResponsiveness",
            0,
        )],
    ));

    list.push(with_commands(
        item(
            "hibernation_off",
            "Hibernação e hiberfil.sys",
            "Desliga a hibernação e apaga o hiberfil.sys — devolve o tamanho da RAM em disco",
            SystemGroup::Performance,
            vec![],
        ),
        vec![cmd(
            "powercfg",
            &["-h", "off"],
            "powercfg",
            &["-h", "on"],
        )],
    ));

    list.push(with_commands(
        item(
            "memory_compression",
            "Compactação de memória",
            "Desativa a compressão de páginas do Windows (MMAgent)",
            SystemGroup::Performance,
            vec![],
        ),
        vec![cmd(
            "powershell.exe",
            &[
                "-NoProfile",
                "-Command",
                "Disable-MMAgent -MemoryCompression",
            ],
            "powershell.exe",
            &[
                "-NoProfile",
                "-Command",
                "Enable-MMAgent -MemoryCompression",
            ],
        )],
    ));

    list.push(item(
        "vbs_off",
        "Virtualização baseada em segurança (VBS)",
        "Desliga o VBS e o HVCI — ganho real em jogos, custo real em proteção de kernel",
        SystemGroup::Performance,
        vec![regm(
            "SYSTEM\\CurrentControlSet\\Control\\DeviceGuard",
            "EnableVirtualizationBasedSecurity",
            0,
        )],
    ));

    list.push(item(
        "spectre_mitigations",
        "Mitigações Spectre/Meltdown",
        "Desativa as mitigações de CPU por padrão — mais desempenho, menos isolamento",
        SystemGroup::Performance,
        vec![
            regm(
                "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management",
                "FeatureSettingsOverride",
                3,
            ),
            regm(
                "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management",
                "FeatureSettingsOverrideMask",
                3,
            ),
        ],
    ));

    list.push(with_commands(
        item(
            "last_access",
            "Último acesso do NTFS",
            "Desliga o registro de último acesso a arquivos, que gera escrita extra em cada leitura",
            SystemGroup::Performance,
            vec![],
        ),
        vec![cmd(
            "fsutil",
            &["behavior", "set", "disablelastaccess", "1"],
            "fsutil",
            &["behavior", "set", "disablelastaccess", "0"],
        )],
    ));

    list.push(with_tasks(
        item(
            "ceip_tasks",
            "Tarefas de telemetria agendadas",
            "Desativa Compatibility Appraiser, ProgramDataUpdater, StartupAppTask e as duas tarefas do CEIP",
            SystemGroup::Performance,
            vec![],
        ),
        vec![
            "\\Microsoft\\Windows\\Application Experience\\Microsoft Compatibility Appraiser",
            "\\Microsoft\\Windows\\Application Experience\\ProgramDataUpdater",
            "\\Microsoft\\Windows\\Application Experience\\StartupAppTask",
            "\\Microsoft\\Windows\\Customer Experience Improvement Program\\Consolidator",
            "\\Microsoft\\Windows\\Customer Experience Improvement Program\\UsbCeip",
        ],
    ));

    list.push(item(
        "edge_background",
        "Edge em segundo plano",
        "Impede o Edge de continuar rodando depois de fechar as janelas",
        SystemGroup::Performance,
        vec![regm(EDGE, "BackgroundModeEnabled", 0)],
    ));

    // ---- rede
    list.push(with_commands(
        item(
            "flush_dns",
            "Cache de DNS",
            "Limpa o cache de resolução de nomes (seguro, sem reinício)",
            SystemGroup::Network,
            vec![],
        ),
        vec![cmd("ipconfig", &["/flushdns"], "", &[])],
    ));

    list.push(with_commands(
        item(
            "winsock_reset",
            "Reset do Winsock",
            "Restaura a pilha de rede ao padrão do Windows — exige reinício e derruba VPNs até lá",
            SystemGroup::Network,
            vec![],
        ),
        vec![cmd("netsh", &["winsock", "reset"], "", &[])],
    ));

    list
}

// ---------------------------------------------------------------- backup

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Origin {
    kind: u32,
    data_hex: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct BackupFile {
    regs: BTreeMap<String, Origin>,
    services: BTreeMap<String, u32>,
    tasks: BTreeMap<String, bool>,
    done: BTreeSet<String>,
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

fn backup_path() -> PathBuf {
    sys::system_tweaks_backup_file()
}

fn load_backup() -> BackupFile {
    std::fs::read_to_string(backup_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_backup(backup: &BackupFile) -> bool {
    match serde_json::to_string_pretty(backup) {
        Ok(text) => std::fs::write(backup_path(), text).is_ok(),
        Err(_) => false,
    }
}

fn hive_tag(hive: Hive) -> &'static str {
    match hive {
        Hive::CurrentUser => "hkcu",
        Hive::LocalMachine => "hklm",
    }
}

fn reg_key(write: &RegWrite) -> String {
    format!(
        "{}|{}|{}",
        hive_tag(write.hive),
        write.key.to_lowercase(),
        write.value.to_lowercase()
    )
}

// ---------------------------------------------------------------- tarefas agendadas

fn split_task(full: &str) -> (String, String) {
    let trimmed = full.trim_start_matches('\\');
    match trimmed.rsplit_once('\\') {
        Some((path, name)) => (format!("\\{path}"), name.to_string()),
        None => ("\\".to_string(), trimmed.to_string()),
    }
}

fn task_state(full: &str) -> Option<String> {
    let (path, name) = split_task(full);
    let script = format!(
        "$t = Get-ScheduledTask -TaskPath '{}' -TaskName '{}' -ErrorAction SilentlyContinue; if ($t) {{ $t.State }} else {{ 'MISSING' }}",
        path, name
    );
    let out = sys::command_output("powershell.exe", &["-NoProfile", "-Command", &script]);
    let text = out.trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn set_task(full: &str, enable: bool) -> bool {
    let (path, name) = split_task(full);
    let verb = if enable {
        "Enable-ScheduledTask"
    } else {
        "Disable-ScheduledTask"
    };
    let script = format!(
        "$t = Get-ScheduledTask -TaskPath '{}' -TaskName '{}' -ErrorAction SilentlyContinue; if ($t) {{ {verb} -InputObject $t | Out-Null; 'ok' }} else {{ 'missing' }}",
        path, name
    );
    let out = sys::command_output("powershell.exe", &["-NoProfile", "-Command", &script]);
    out.contains("ok")
}

// ---------------------------------------------------------------- estado

/// Estado de vários ajustes numa passada. Tarefas agendadas usam o backup como
/// prova de que fomos nós que desativamos — consultar o agendador a cada reload
/// custava segundos de UI travada.
pub fn applied_states(items: &[TweakItem]) -> Vec<bool> {
    let backup = load_backup();
    items
        .iter()
        .map(|item| {
            if item.regs.is_empty() && item.services.is_empty() && item.tasks.is_empty() {
                return backup.done.contains(item.id);
            }
            let regs_ok = item.regs.iter().all(|write| {
                sys::read_value(write.hive, write.key, write.value)
                    .map(|current| current.data == write.target().data)
                    .unwrap_or(false)
            });
            let services_ok = item
                .services
                .iter()
                .all(|service| sys::service_start_type(service.name) == Some(service.start));
            let tasks_ok = item
                .tasks
                .iter()
                .all(|task| backup.tasks.contains_key(*task));
            regs_ok && services_ok && tasks_ok
        })
        .collect()
}

pub fn is_applied(item: &TweakItem) -> bool {
    applied_states(std::slice::from_ref(item))[0]
}

pub fn has_backup() -> bool {
    backup_path().exists()
}

pub fn backup_file() -> PathBuf {
    backup_path()
}

#[derive(Clone, Debug, Default)]
pub struct ApplyReport {
    pub changed: usize,
    pub failed: Vec<String>,
}

fn apply_reg(write: &RegWrite, backup: &mut BackupFile) -> bool {
    let key = reg_key(write);
    if !backup.regs.contains_key(&key) {
        let origin = match sys::read_value(write.hive, write.key, write.value) {
            Some(value) => Origin {
                kind: value.kind,
                data_hex: hex_encode(&value.data),
            },
            None => Origin {
                kind: u32::MAX,
                data_hex: String::new(),
            },
        };
        backup.regs.insert(key, origin);
    }
    if !sys::key_exists(write.hive, write.key) {
        sys::create_key(write.hive, write.key);
    }
    sys::write_value(write.hive, write.key, write.value, &write.target())
}

fn revert_reg(write: &RegWrite, backup: &mut BackupFile) -> bool {
    let key = reg_key(write);
    match backup.regs.remove(&key) {
        Some(origin) if origin.kind == u32::MAX => {
            sys::delete_value(write.hive, write.key, write.value);
            true
        }
        Some(origin) => match hex_decode(&origin.data_hex) {
            Some(data) => {
                if !sys::key_exists(write.hive, write.key) {
                    sys::create_key(write.hive, write.key);
                }
                sys::write_value(
                    write.hive,
                    write.key,
                    write.value,
                    &RegValue {
                        kind: origin.kind,
                        data,
                    },
                )
            }
            None => false,
        },
        None => true,
    }
}

fn apply(item: &TweakItem, backup: &mut BackupFile) -> bool {
    let mut ok = true;
    for write in &item.regs {
        ok = apply_reg(write, backup) && ok;
    }
    for service in &item.services {
        if !backup.services.contains_key(service.name) {
            if let Some(start) = sys::service_start_type(service.name) {
                backup.services.insert(service.name.to_string(), start);
            }
        }
        let changed = sys::service_set_start_type(service.name, service.start);
        if changed {
            if service.start == 4 {
                let _ = sys::service_control(service.name, "stop");
            } else {
                let _ = sys::service_control(service.name, "start");
            }
        }
        ok = changed && ok;
    }
    for task in &item.tasks {
        if !backup.tasks.contains_key(*task) {
            let was_enabled = task_state(task)
                .map(|state| !state.eq_ignore_ascii_case("disabled"))
                .unwrap_or(true);
            backup.tasks.insert(task.to_string(), was_enabled);
        }
        ok = set_task(task, false) && ok;
    }
    for command in &item.commands {
        let ran = sys::run(command.program, command.args)
            .map(|out| out.status.success())
            .unwrap_or(false);
        if ran {
            backup.done.insert(item.id.to_string());
        }
        ok = ran && ok;
    }
    ok
}

fn revert(item: &TweakItem, backup: &mut BackupFile) -> bool {
    let mut ok = true;
    for write in &item.regs {
        ok = revert_reg(write, backup) && ok;
    }
    for service in &item.services {
        if let Some(origin) = backup.services.remove(service.name) {
            if sys::service_set_start_type(service.name, origin) && origin != 4 {
                let _ = sys::service_control(service.name, "start");
            }
        }
    }
    for task in &item.tasks {
        let was_enabled = backup.tasks.remove(*task).unwrap_or(true);
        if was_enabled {
            ok = set_task(task, true) && ok;
        }
    }
    for command in &item.commands {
        if !command.undo_program.is_empty() && backup.done.remove(item.id) {
            ok = sys::run(command.undo_program, command.undo_args)
                .map(|out| out.status.success())
                .unwrap_or(false)
                && ok;
        }
    }
    ok
}

pub fn apply_many(items: &[TweakItem]) -> ApplyReport {
    let mut backup = load_backup();
    let mut report = ApplyReport::default();
    for item in items {
        if apply(item, &mut backup) {
            report.changed += 1;
        } else {
            report
                .failed
                .push(format!("{} (requer administrador?)", item.name));
        }
    }
    save_backup(&backup);
    report
}

pub fn apply_one(item: &TweakItem) -> bool {
    let mut backup = load_backup();
    let ok = apply(item, &mut backup);
    save_backup(&backup);
    ok
}

pub fn revert_one(item: &TweakItem) -> bool {
    let mut backup = load_backup();
    let ok = revert(item, &mut backup);
    save_backup(&backup);
    ok
}

pub fn revert_all(items: &[TweakItem]) -> usize {
    let mut backup = load_backup();
    let mut count = 0;
    for item in items {
        if revert(item, &mut backup) {
            count += 1;
        }
    }
    save_backup(&backup);
    count
}
