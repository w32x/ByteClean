<p align="center">
  <img src="src/voidcleaner/assets/byteclean-256.png" width="112" alt="Ícone do ByteClean: escudo laranja em quadrado escuro">
</p>

<h1 align="center">ByteClean</h1>

<p align="center">
  Limpeza de disco, desempenho, privacidade, varredura YARA e ajustes do Windows 11 num executável só, com UAC no arranque e backup do que foi mexido.
</p>

<p align="center">
  <img alt="Rust 2021" src="https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=white">
  <img alt="Windows 11 x64" src="https://img.shields.io/badge/Windows%2011-x64-0078D4?style=flat-square&logo=windows11&logoColor=white">
  <img alt="egui 0.36.2" src="https://img.shields.io/badge/egui-0.36.2-FF6B2B?style=flat-square">
  <img alt="Licença MIT" src="https://img.shields.io/badge/licen%C3%A7a-MIT-yellow?style=flat-square">
  <img alt="Administrador" src="https://img.shields.io/badge/manifesto-requireAdministrator-B45309?style=flat-square">
  <a href="https://github.com/w32x"><img alt="GitHub w32x" src="https://img.shields.io/badge/GitHub-w32x-181717?style=flat-square&logo=github&logoColor=white"></a>
  <a href="https://github.com/w32x/ByteClean/stargazers"><img alt="Estrelas no GitHub" src="https://img.shields.io/github/stars/w32x/ByteClean?style=flat-square&label=estrelas&color=FF6B2B&logo=github&logoColor=white"></a>
</p>

## O que é

ByteClean junta a manutenção que normalmente fica espalhada entre scripts, painéis do Windows e utilitários de terceiros. O workspace tem dois crates: `voidcore` é a biblioteca com a lógica (e os testes), `voidcleaner` é o binário `ByteClean`, que só desenha e dispara as tarefas em threads próprias.

O manifesto do executável é `requireAdministrator`: o UAC abre o app já elevado, o que garante acesso aos alvos de limpeza, às chaves do registro, aos serviços e aos comandos de sistema. A pasta de dados é `%LOCALAPPDATA%\VOIDCLEANNER`, e todo backup que permite reverter fica em `%LOCALAPPDATA%\VOIDCLEANNER\backups`.

## Funcionalidades

As telas ficam em quatro grupos:

| Grupo | Telas |
| --- | --- |
| **Limpeza** | Limpeza, Armazenamento |
| **Desempenho** | Desempenho, Atualizações |
| **Privacidade** | Privacidade, Segurança |
| **Sistema** | Ajustes, Programas, Rede |

### Limpeza

- **Limpeza**: temporários, caches e sobras do perfil e do sistema, com tamanho medido por alvo, itens recuperáveis, rastros no registro e pendências agendadas para o boot. Em sessão padrão parte dos alvos falha por permissão; em administrador todos entram na conta.
- **Armazenamento**:
  - **Duplicados**: arquivos acima de 1 MB comparados por tamanho, cabeçalho e SHA-256 completo; apagar cópias mantém a primeira.
  - **Grandes**: os 200 maiores acima de 200 MB.
  - **Pastas vazias**: remoção de baixo para cima, conferindo que a pasta segue vazia.
  - **Triturador**: destruição permanente em 3 passes (aleatório, zeros e uns), com `fsync` a cada passe, renomeação aleatória e remoção. Sem lixeira. Em SSD o TRIM pode manter blocos físicos antigos, como o próprio app avisa.

### Desempenho

- **Modo Jogo**: pausa DiagTrack, SysMain e Windows Search, aplica o plano de alto desempenho, desliga a captura do Game Bar, esvazia a standby list e sobe a resolução do timer para 0,5 ms. Desativar reverte tudo.
- **Liberar memória agora**: esvazia a standby list sob demanda.
- **Inicialização**: controla os aplicativos que sobem com o Windows. Os originais ficam em `backups\startup.json`.
- **Hardware**: leitura ao vivo de CPU, memória, rede e uso.
- **Atualizações**: `winget upgrade --include-unknown` em lote e inventário de drivers/dispositivos com problema via `pnputil`.

### Privacidade

- **Privacidade**: catálogo de telemetria do sistema com interruptor por item, aplicação em lote e reversão a partir do backup em `backups\telemetry.json`.
- **Segurança**: motor YARA próprio, com regras base e heurística de PE, scripts e persistência. Os alvos são escolhidos pelo usuário e a varredura roda em thread própria.

### Sistema

- **Ajustes**: catálogo baseado em Win11Debloat e otm.bat, com aplicação e reversão por item. Cada valor anterior é gravado em `backups\system_tweaks.json`; reverter devolve o original ou apaga o valor que não existia.
- **Programas**: pacotes da Store marcados como bloatware e o inventário completo de programas instalados, com desinstalação e limpeza de rastros (backup em `backups\uninstall`).
- **Rede**: limpeza de cache DNS, ARP, DHCP, Winsock, TCP/IP e perfis Wi-Fi salvos. Tudo é estado que o Windows reconstrói; nenhuma regra de firewall ou senha é alterada.

## Como usar

1. Execute o `ByteClean.exe` e aceite o UAC.
2. Escolha o grupo e a tela. Cada tela tem seu próprio botão de análise ou varredura.
3. Marque o que quer tratar e aplique (`Limpar`, `Aplicar tudo`, `Ativar`, `Ativar Modo Jogo`). O que pode ser desfeito tem `Reverter tudo` ou `Desativar`; itens que exigem reinício mostram o aviso `e reinicie para valer`.
4. Confirme antes do que é definitivo: apagar duplicados mantém a primeira cópia; o triturador não passa pela lixeira. Pastas e arquivos do Armazenamento exigem confirmação própria.

## Como compilar

Pré-requisitos: Windows 11 x64, Rust com alvo MSVC e Visual Studio Build Tools (workload C++).

```powershell
cargo build --release
```

O executável sai em `target\release\ByteClean.exe`; o `build.rs` embute o manifesto `requireAdministrator` e o ícone `src\voidcleaner\assets\icon.ico`.

Para abrir a interface sem UAC (só para teste visual):

```powershell
$env:BYTECLEAN_TESTE_SEM_ADMIN = "1"
cargo build --release -p voidcleaner
Remove-Item Env:BYTECLEAN_TESTE_SEM_ADMIN
```

Testes da lógica (o binário não roda como harness de teste porque o manifesto `requireAdministrator` impede o `libtest` de iniciar, erro 740):

```powershell
cargo test --release -p voidcore
```

## Estrutura

```text
ByteClean/
├─ src/
│  ├─ voidcore/              biblioteca de lógica e testes
│  │  ├─ cleanup.rs          alvos de limpeza e medição
│  │  ├─ storage.rs          duplicados, grandes, vazias, triturador
│  │  ├─ gamemode.rs         Modo Jogo e reversão
│  │  ├─ hardware.rs         leitura ao vivo de hardware
│  │  ├─ startup.rs, startapps.rs, task.rs
│  │  ├─ telemetry.rs        catálogo de telemetria e backup
│  │  ├─ tweaks.rs           ajustes do sistema e backup
│  │  ├─ uninstall.rs, bloatware.rs
│  │  ├─ net.rs              cache de rede e perfis Wi-Fi
│  │  ├─ updates.rs          winget e pnputil
│  │  ├─ yara.rs, scanner.rs motor YARA e heurística
│  │  ├─ registry.rs, sys.rs, vendor.rs, ctxmenu.rs
│  │  ├─ gamebar.rs, job.rs
│  │  └─ lib.rs
│  └─ voidcleaner/           binário ByteClean (egui)
│     ├─ src/
│     │  ├─ app.rs           grupos e roteamento das telas
│     │  ├─ strings.rs       todo o texto visível
│     │  ├─ screens/         cleaner, storage, performance, updates, privacy,
│     │  │                   security, tweaks, programs, network, common
│     │  ├─ ui/              widgets e cabeçalhos
│     │  └─ main.rs          arranque e ícone da janela
│     ├─ assets/
│     │  ├─ icon.ico         ícone do exe e da janela
│     │  └─ byteclean-256.png    ícone deste README
│     └─ build.rs            manifesto e ícone do executável
├─ scripts/                  utilitários PowerShell de QA visual (captura, clique, rolagem)
└─ Cargo.toml                workspace
```

## English

ByteClean is a native Windows 11 cleanup, debloat and tweak tool in Rust and egui: temporary files, SHA-256 duplicate finder, large files, empty folders, a 3-pass shredder, Game Mode with rollback, a YARA scanner, telemetry catalog, system tweaks and Store bloatware removal, each with a backup. Runs with UAC at startup and has BYTECLEAN_TESTE_SEM_ADMIN=1 for UI testing without elevation. No Electron and no web runtime. See the Portuguese sections above for the full details.

<p align="center">Feito por <a href="https://github.com/w32x">@w32x</a> · outros apps: <a href="https://github.com/w32x/ThermalStrike">ThermalStrike</a> · <a href="https://github.com/w32x/ByteClean">ByteClean</a> · <a href="https://github.com/w32x/OptiScaler">OptiScaler</a> · <a href="https://github.com/w32x/WinBoot">WinBoot</a> · <a href="https://w32x.github.io/">site</a></p>

<p align="center">Se este app te poupou tempo, deixa uma estrela no repositório: <a href="https://github.com/w32x/ByteClean/stargazers">github.com/w32x/ByteClean</a>.</p>
