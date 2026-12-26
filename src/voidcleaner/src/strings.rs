// idioma: Rust 2024, arquivo: strings.rs, runtime: desktop (egui), alvo: voidcleaner
//! A tabela de texto da interface. Nenhum rótulo visível nasce fora daqui.

pub const APP_NAME: &str = "ByteClean";

// ---- grupos do trilho
pub const GROUP_CLEAN: &str = "Limpeza";
pub const GROUP_PERFORMANCE: &str = "Desempenho";
pub const GROUP_PRIVACY: &str = "Privacidade";
pub const GROUP_SYSTEM: &str = "Sistema";

// ---- telas
pub const SCREEN_CLEAN: &str = "Limpeza";
pub const SCREEN_CLEAN_SUB: &str = "Temporários, caches e sobras";
pub const SCREEN_STORAGE: &str = "Armazenamento";
pub const SCREEN_STORAGE_SUB: &str = "Duplicados, grandes e vazias";
pub const SCREEN_PERFORMANCE: &str = "Desempenho";
pub const SCREEN_PERFORMANCE_SUB: &str = "Modo jogo, CPU e inicialização";
pub const SCREEN_UPDATES: &str = "Atualizações";
pub const SCREEN_UPDATES_SUB: &str = "winget e drivers";
pub const SCREEN_PRIVACY: &str = "Privacidade";
pub const SCREEN_PRIVACY_SUB: &str = "Telemetria e rastros";
pub const SCREEN_SECURITY: &str = "Segurança";
pub const SCREEN_SECURITY_SUB: &str = "Varredura YARA";
pub const SCREEN_TWEAKS: &str = "Ajustes";
pub const SCREEN_TWEAKS_SUB: &str = "Sistema e Explorador";
pub const SCREEN_PROGRAMS: &str = "Programas";
pub const SCREEN_PROGRAMS_SUB: &str = "Desinstalar e limpar";
pub const SCREEN_NETWORK: &str = "Rede";
pub const SCREEN_NETWORK_SUB: &str = "Perfis e DNS";

// ---- ações gerais
pub const ACTION_SCAN: &str = "Analisar";
pub const ACTION_CLEAN: &str = "Limpar";
pub const ACTION_CANCEL: &str = "Cancelar";
pub const ACTION_REFRESH: &str = "Atualizar";
pub const ACTION_SELECT_ALL: &str = "Marcar tudo";
pub const ACTION_SELECT_NONE: &str = "Desmarcar";
pub const ACTION_ADD_FOLDER: &str = "Adicionar pasta";
pub const ACTION_CONFIRM: &str = "Confirmar";
pub const ACTION_DELETE: &str = "Apagar";
pub const ACTION_REMOVE: &str = "Remover";
pub const ACTION_REMOVE_ITEM: &str = "Remover";
pub const ACTION_ENABLE: &str = "Ativar";
pub const ACTION_DISABLE: &str = "Desativar";
pub const ACTION_REVERT_ALL: &str = "Reverter tudo";
pub const ACTION_APPLY_ALL: &str = "Aplicar tudo";
pub const ACTION_DISABLE_ALL: &str = "Desativar tudo";
pub const ACTION_RENEW: &str = "Renovar";
pub const ACTION_RESTART: &str = "Reiniciar";
pub const ACTION_FORGET: &str = "Esquecer";

// ---- estados
pub const STATE_ACTIVE: &str = "ativo";
pub const STATE_INACTIVE: &str = "inativo";
pub const DONE: &str = "concluído";
pub const FAILED: &str = "falhou";
pub const REMOVED: &str = "removido";
pub const CHANGED: &str = "alterado";
pub const APPLIED: &str = "aplicado";
pub const RESTORED: &str = "restaurado";
pub const DISABLED: &str = "desativado";
pub const OF: &str = "de";
pub const NO_ERRORS: &str = "sem erros";
pub const FAILURES: &str = "falhas";
pub const NOTHING_SELECTED: &str = "nenhum item selecionado";
pub const REQUIRES_ADMIN: &str = "requer administrador";
pub const REBOOT_HINT: &str = " · reinicie para valer";
pub const PROTECTED: &str = "protegido";
pub const RECOMMENDED: &str = "recomendado";
pub const SELECTED: &str = "selecionado(s)";
pub const PICK_TITLE: &str = "Escolher pasta";
pub const PICK_HINT: &str = "escolha a pasta na janela do sistema";

// ---- limpeza
pub const CLEAN_SUBTITLE_ADMIN: &str = "Sessão de administrador: todos os alvos entram na conta.";
pub const CLEAN_SUBTITLE_STANDARD: &str = "Sessão padrão: parte dos alvos falha por permissão.";
pub const RECOVERABLE: &str = "Recuperável";
pub const FILES: &str = "Arquivos";
pub const LAST_CLEAN: &str = "Última limpeza";
pub const FREED: &str = "liberados";
pub const FILE_ONE: &str = "arquivo";
pub const FILE_MANY: &str = "arquivos";
pub const TRACES: &str = "rastro(s) no registro";
pub const PENDING_BOOT: &str = "agendado(s) para o boot";
pub const STUCK: &str = "travado(s)";
pub const EMPTY_TITLE: &str = "Nada medido ainda";
pub const EMPTY_BODY: &str = "Analisar varre os alvos e mede o que dá para liberar.";
pub const NOTHING_TITLE: &str = "Nada para limpar";
pub const NOTHING_BODY: &str = "A varredura não achou sobra com tamanho nos alvos.";

// ---- armazenamento
pub const STORAGE_SUBTITLE: &str =
    "Duplicados por hash, arquivos grandes, pastas vazias e destruição permanente";
pub const TAB_DUPLICATES: &str = "Duplicados";
pub const TAB_LARGE: &str = "Grandes";
pub const TAB_EMPTY: &str = "Vazias";
pub const TAB_SHREDDER: &str = "Triturador";
pub const FREE_OF: &str = "livres";
pub const STORAGE_ROOTS: &str = "Pastas analisadas";
pub const STORAGE_ROOTS_HINT: &str = "clique para remover";
pub const GROUP_ONE: &str = "grupo";
pub const GROUP_MANY: &str = "grupos";
pub const EMPTY_ONE: &str = "pasta";
pub const EMPTY_MANY: &str = "pastas";
pub const SHRED_FILES: &str = "arquivo(s) destruído(s)";
pub const SHRED_BYTES: &str = "bytes sobrescritos";
pub const ACTION_FIND_DUPLICATES: &str = "Procurar duplicados";
pub const ACTION_FIND_LARGE: &str = "Procurar acima de 200 MB";
pub const ACTION_FIND_EMPTY: &str = "Procurar pastas vazias";
pub const ACTION_DELETE_COPIES: &str = "Apagar cópias";
pub const ACTION_CONFIRM_DELETE: &str = "Confirmar exclusão";
pub const ACTION_CONFIRM_SHRED: &str = "Confirmar destruição";
pub const ACTION_SHRED: &str = "Triturar alvos";
pub const EACH: &str = "cada";
pub const COPIES_REMOVED: &str = "cópia(s) removida(s)";
pub const CONFIRM_COPIES: &str = "confirme para apagar todas as cópias, mantendo a primeira";
pub const CONFIRM_PERMANENT: &str = "confirme para apagar permanentemente";
pub const DUPLICATES_EMPTY_TITLE: &str = "Nenhum grupo carregado";
pub const DUPLICATES_EMPTY_BODY: &str =
    "Arquivos acima de 1 MB são comparados por tamanho, cabeçalho e SHA-256 completo";
pub const LARGE_EMPTY_TITLE: &str = "Nenhum arquivo grande carregado";
pub const LARGE_EMPTY_BODY: &str = "A varredura lista os 200 maiores acima do limite";
pub const EMPTY_EMPTY_TITLE: &str = "Nenhuma pasta vazia carregada";
pub const EMPTY_EMPTY_BODY: &str =
    "A remoção acontece de baixo para cima e confirma que a pasta segue vazia";
pub const SHRED_EMPTY_TITLE: &str = "Nenhum alvo no triturador";
pub const SHRED_EMPTY_BODY: &str =
    "Adicione arquivos ou pastas; a destruição é permanente e sem lixeira";
pub const SHRED_HINT: &str = "3 passes: aleatório, zeros e uns; depois renomeia e apaga";
pub const SHRED_FOOTNOTE: &str = "Sobrescrita com fsync a cada passe, renomeação aleatória e remoção. Em SSD o TRIM pode manter blocos físicos antigos.";

// ---- desempenho
pub const PERFORMANCE_SUBTITLE: &str =
    "Ajustes temporários, controle de inicialização e leitura ao vivo do hardware";
pub const GAME_MODE: &str = "Modo Jogo";
pub const GAME_MODE_DETAIL: &str = "Pausa DiagTrack, SysMain e Windows Search, aplica plano de alto desempenho, desliga a captura do Game Bar, esvazia a standby list e sobe a resolução do timer para 0,5 ms. Tudo é revertido ao desativar.";
pub const ACTION_GAME_ON: &str = "Ativar Modo Jogo";
pub const ACTION_GAME_OFF: &str = "Desativar e restaurar";
pub const ACTION_FREE_MEMORY: &str = "Liberar memória agora";
pub const MEM_STANDBY_OK: &str = "standby list: esvaziada";
pub const MEM_WORKING_OK: &str = "working sets: liberados";
pub const MEM_NO_PERMISSION: &str = "sem permissão";
pub const STARTUP_TITLE: &str = "Inicialização automática";
pub const STARTUP_ONE: &str = "ativo";
pub const STARTUP_MANY: &str = "ativos";
pub const STARTUP_READING: &str = "Lendo inicialização automática";
pub const STARTUP_READ: &str = "Inicialização lida";
pub const STARTUP_EMPTY_TITLE: &str = "Nenhum item de inicialização";
pub const STARTUP_EMPTY_BODY: &str = "Run keys e pastas Startup estão vazias";
pub const STARTUP_STALE: &str = "programa ausente";
pub const STARTUP_TASK: &str = "tarefa de logon";
pub const HARDWARE_TITLE: &str = "Hardware";
pub const HARDWARE_CPU: &str = "CPU";
pub const HARDWARE_MEMORY: &str = "Memória";
pub const HARDWARE_NETWORK: &str = "Rede";
pub const CORES: &str = "núcleos";
pub const HARDWARE_READING: &str = "lendo";
pub const SWAP: &str = "swap";
pub const UPTIME: &str = "sessão ligada há";
pub const DOWNLOAD: &str = "Download";
pub const UPLOAD: &str = "Upload";
pub const PROCESSES_TITLE: &str = "Processos por uso";
pub const PROCESSES_EMPTY_TITLE: &str = "Nenhum processo lido";
pub const PROCESSES_EMPTY_BODY: &str = "O sampler preenche a lista no próximo segundo";

// ---- atualizações
pub const UPDATES_SUBTITLE: &str = "Programas pelo winget, drivers pelo pnputil, tudo em lote";
pub const ACTION_CHECK_UPDATES: &str = "Verificar atualizações";
pub const ACTION_UPGRADE_ALL: &str = "Atualizar tudo";
pub const ACTION_UPDATE: &str = "Atualizar";
pub const WINGET_MISSING: &str = "winget não encontrado";
pub const UPDATE_ONE: &str = "atualização";
pub const UPDATE_MANY: &str = "atualizações";
pub const UPDATE_NO_ERRORS: &str = "sem erros";
pub const UPDATE_ERRORS: &str = "erro(s)";
pub const UPDATE_DONE: &str = "atualização concluída";
pub const UPDATE_FAILED: &str = "atualização falhou";
pub const UPDATES_EMPTY_TITLE: &str = "Nenhuma atualização carregada";
pub const UPDATES_EMPTY_BODY: &str = "Verificar atualizações lê winget upgrade --include-unknown";
pub const DRIVERS_TITLE: &str = "Drivers";
pub const ACTION_LOAD_DRIVERS: &str = "Carregar inventário";
pub const ACTION_SCAN_DRIVERS: &str = "Procurar drivers";
pub const DRIVERS_READING: &str = "Lendo inventário de drivers";
pub const DRIVERS_READ: &str = "Inventário lido";
pub const DRIVERS_EMPTY_TITLE: &str = "Inventário de drivers não carregado";
pub const DRIVERS_EMPTY_BODY: &str = "A leitura usa pnputil /enum-drivers e não altera nada";
pub const DRIVER_ONE: &str = "driver";
pub const DRIVER_MANY: &str = "drivers";
pub const PROBLEM_ONE: &str = "dispositivo com problema";
pub const PROBLEM_MANY: &str = "dispositivos com problema";
pub const PROBLEMS_TITLE: &str = "Dispositivos com problema";
pub const OUTPUT_TITLE: &str = "Saída";
pub const OUTPUT_EMPTY: &str = "sem saída registrada";

// ---- privacidade
pub const PRIVACY_SUBTITLE: &str =
    "Desligue telemetria, publicidade e recursos de IA sem perder a volta";
pub const TELEMETRY_STATE: &str = "Estado da telemetria";
pub const PRIVACY_BACKUP_YES: &str =
    "Backup automático disponível: cada valor original foi gravado antes da alteração";
pub const PRIVACY_BACKUP_NO: &str =
    "Sem backup neste perfil — ajustes que o próprio Windows já desligou aparecem como desativado";
pub const APPLIED_ONE: &str = "ajuste aplicado";
pub const APPLIED_MANY: &str = "ajustes aplicados";
pub const REVERTED_ONE: &str = "ajuste revertido";
pub const REVERTED_MANY: &str = "ajustes revertidos";
pub const STARTAPPS_TITLE: &str = "Entradas do Iniciar";
pub const STARTAPPS_PRESENT: &str = "Introdução e Backup presentes";
pub const STARTAPPS_REMOVED: &str = "removidas";
pub const STARTAPPS_NOTE: &str = "As duas entradas vivem dentro do pacote de sistema MicrosoftWindows.Client.CBS. A remoção edita o manifesto, re-registra o pacote e limpa o AppRepository. Manifesto e banco são copiados para %LOCALAPPDATA%\\VOIDCLEANNER\\backups\\startapps\\ antes de qualquer escrita; a troca do banco vale após reiniciar.";
pub const ACTION_STARTAPPS_REMOVE: &str = "Remover do Iniciar";
pub const ACTION_STARTAPPS_RESTORE: &str = "Restaurar manifesto";

// ---- protocolo Game Bar
pub const GAMEBAR_TITLE: &str = "Protocolo Game Bar";
pub const GAMEBAR_NOTE: &str = "O protocolo ms-gamebar ficou sem handler depois da remoção do Xbox Game Bar. Neutralizar registra um comando que engole a chamada: sem prompt da Store e sem reinstalar o app. O comando anterior é gravado em backups/gamebar antes da escrita.";
pub const GAMEBAR_ORPHANED: &str = "órfão · prompt ativo";
pub const GAMEBAR_NEUTRALIZED: &str = "neutralizado";
pub const GAMEBAR_ABSENT: &str = "protocolo ausente";
pub const GAMEBAR_BOUND: &str = "handler presente";
pub const ACTION_GAMEBAR_APPLY: &str = "Neutralizar prompt";
pub const ACTION_GAMEBAR_REVERT: &str = "Restaurar protocolo";
pub const GAMEBAR_APPLIED: &str = "prompt do Game Bar suprimido";
pub const GAMEBAR_REVERTED: &str = "protocolo devolvido ao estado original";

// ---- ajustes
pub const TWEAKS_SUBTITLE: &str =
    "O que o Win11Debloat e o otm.bat fazem, com volta garantida por backup";
pub const TWEAKS_STATE: &str = "Estado dos ajustes";
pub const TWEAKS_BACKUP_YES: &str = "Cada valor anterior foi gravado em backups/system_tweaks.json — o revert devolve o original ou apaga o valor que não existia";
pub const TWEAKS_BACKUP_NO: &str =
    "Sem backup ainda: o primeiro ajuste cria o arquivo com os valores originais";

// ---- segurança
pub const SECURITY_SUBTITLE: &str =
    "Motor YARA próprio com heurística de PE, scripts e persistência";
pub const SCAN_TARGETS: &str = "Alvos";
pub const SCAN_TARGETS_HINT: &str = "clique para remover um alvo";
pub const SCAN_NO_TARGETS: &str = "nenhum alvo selecionado";
pub const ACTION_SCAN_TARGETS: &str = "Analisar alvos";
pub const ACTION_OPEN_RULES: &str = "Abrir regras";
pub const FINDINGS: &str = "Achados";
pub const FINDING_ONE: &str = "achado";
pub const FINDING_MANY: &str = "achados";
pub const RULE_ONE: &str = "regra carregada";
pub const RULE_MANY: &str = "regras carregadas";
pub const SECURITY_EMPTY_TITLE: &str = "Pronto para varrer";
pub const SECURITY_EMPTY_BODY: &str =
    "Escolha os alvos e execute; regras YARA e heurística rodam no mesmo passe";
pub const SECURITY_CLEAN_TITLE: &str = "Nenhuma ameaça encontrada";
pub const SECURITY_CLEAN_BODY: &str = "As regras base e a heurística de PE/scripts não dispararam";
pub const SCANNED: &str = "analisados";
pub const SKIPPED: &str = "ignorados";
pub const RESULT: &str = "Resultado";
pub const CLEAN: &str = "limpo";
pub const CRITICAL_ONE: &str = "crítica";
pub const CRITICAL_MANY: &str = "críticas";
pub const HIGH_ONE: &str = "alta";
pub const HIGH_MANY: &str = "altas";
pub const LOW_MEDIUM: &str = "média/baixa";

// ---- programas
pub const PROGRAMS_SUBTITLE: &str =
    "Pacotes da Store marcados como bloatware e o inventário de programas instalados";
pub const TAB_BLOAT: &str = "Bloatware";
pub const TAB_APPS: &str = "Programas";
pub const ACTION_LIST_BLOAT: &str = "Listar pacotes";
pub const ACTION_LIST_APPS: &str = "Listar programas";
pub const ACTION_REMOVE_SELECTED: &str = "Remover selecionados";
pub const ACTION_UNINSTALL: &str = "Desinstalar";
pub const PACKAGE_ONE: &str = "pacote";
pub const PACKAGE_MANY: &str = "pacotes";
pub const PROGRAM_ONE: &str = "programa";
pub const PROGRAM_MANY: &str = "programas";
pub const BLOAT_READING: &str = "Lendo pacotes da Store";
pub const BLOAT_READ: &str = "Pacotes lidos";
pub const APPS_READING: &str = "Lendo programas instalados";
pub const APPS_READ: &str = "Programas lidos";
pub const BLOAT_EMPTY_TITLE: &str = "Nenhum pacote carregado";
pub const BLOAT_EMPTY_BODY: &str =
    "A lista lê os pacotes Appx do usuário e marca os conhecidos como bloatware";
pub const APPS_EMPTY_TITLE: &str = "Nenhum programa carregado";
pub const APPS_EMPTY_BODY: &str =
    "A lista lê as chaves de desinstalação do registro e o catálogo da Store";
pub const PURGE_KEYS: &str = "chave(s)";
pub const PURGE_DIRS: &str = "pasta(s)";
pub const PURGE_FILES: &str = "arquivo(s)";

// ---- rede
pub const NETWORK_SUBTITLE: &str =
    "Limpe o que a rede guarda e esqueça perfis Wi-Fi salvos, sem mexer em configuração";
pub const NETWORK_CLEAN: &str = "Limpeza";
pub const NET_DNS: &str = "Cache DNS";
pub const NET_DNS_DETAIL: &str =
    "limpa o cache do resolvedor pelos dois caminhos (cmdlet e ipconfig)";
pub const NET_ARP: &str = "Tabela ARP";
pub const NET_ARP_DETAIL: &str =
    "esquece os endereços físicos aprendidos; o Windows reaprende na próxima conversa";
pub const NET_DHCP: &str = "Concessão DHCP";
pub const NET_DHCP_DETAIL: &str =
    "solta e pede de novo o endereço — a conexão cai por alguns segundos";
pub const NET_WINSOCK: &str = "Pilha Winsock";
pub const NET_WINSOCK_DETAIL: &str =
    "reinicia o catálogo de protocolos; o efeito completo só aparece depois de reiniciar";
pub const NET_TCPIP: &str = "TCP/IP";
pub const NET_TCPIP_DETAIL: &str =
    "volta o protocolo ao padrão de fábrica; também exige reinício para valer";
pub const WIFI_PROFILES: &str = "Perfis Wi-Fi";
pub const WIFI_READING: &str = "Lendo perfis Wi-Fi";
pub const WIFI_READ: &str = "Perfis lidos";
pub const WIFI_READING_TITLE: &str = "Lendo perfis Wi-Fi…";
pub const WIFI_READING_BODY: &str =
    "A chamada WLAN roda em segundo plano; a lista aparece sozinha quando terminar";
pub const WIFI_EMPTY_TITLE: &str = "Nenhum perfil Wi-Fi gravado";
pub const WIFI_EMPTY_BODY: &str =
    "A máquina não tem perfis salvos neste usuário, ou o serviço WLAN não respondeu";
pub const WIFI_FORGETTING: &str = "Esquecendo perfil Wi-Fi";
pub const WIFI_FORGOT: &str = "perfil esquecido";
pub const NET_LOG: &str = "Histórico desta sessão";
pub const NET_LOG_EMPTY: &str = "Nenhuma ação executada nesta sessão.";

// ---- telas ainda não portadas
#[allow(dead_code)]
pub const PENDING_TITLE: &str = "Ainda não portada";
#[allow(dead_code)]
pub const PENDING_BODY: &str =
    "A limpeza é a primeira tela do porto. Esta entra na sequência, ligada no mesmo motor.";
