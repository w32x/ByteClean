<p align="center">
  <img src="src/voidcleaner/assets/byteclean.png" width="112" alt="Ícone do ByteClean">
</p>

<h1 align="center">ByteClean</h1>

<p align="center">
  Caixa de ferramentas para Windows 11 em Rust e egui: limpeza de disco, desempenho, privacidade, segurança e ajustes do sistema num só aplicativo nativo.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-DEA584?style=flat-square">
  <img alt="Windows 11 x64" src="https://img.shields.io/badge/Windows%2011-x64-0078D4?style=flat-square">
  <img alt="egui 0.36.2" src="https://img.shields.io/badge/egui-0.36.2-FF6B2B?style=flat-square">
  <img alt="Licença MIT" src="https://img.shields.io/badge/licen%C3%A7a-MIT-yellow?style=flat-square">
  <img alt="Administrador" src="https://img.shields.io/badge/manifesto-requireAdministrator-B45309?style=flat-square">
  <a href="https://github.com/w32x"><img alt="GitHub w32x" src="https://img.shields.io/badge/GitHub-w32x-181717?style=flat-square&logo=github&logoColor=white"></a>
</p>

## O que é

ByteClean reúne, numa interface egui 0.36.2 no padrão carvão e âmbar, a manutenção que normalmente fica espalhada entre scripts, painéis do Windows e utilitários de terceiros. O trabalho pesado mora em `voidcore`, biblioteca Rust testável; a interface `voidcleaner` só desenha e dispara as tarefas em threads próprias.

O executável tem manifesto `requireAdministrator`: o Windows pede UAC antes de abrir, e é isso que garante acesso aos alvos de limpeza, chaves do registro, serviço e comandos de sistema. O ícone (`src/voidcleaner/assets/icon.ico`) é embutido no exe e usado na janela. O trilho de 184 px agrupa as telas em Limpeza, Desempenho, Privacidade e Sistema, com barra âmbar no item ativo, ícone de 16 px e rótulo semibold.

## Funcionalidades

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
- **Inicialização**: controla os aplicativos que sobem com o Windows.
- **Hardware**: leitura ao vivo de CPU, memória, rede e uso.
- **Atualizações**: `winget upgrade --include-unknown` em lote e inventário de drivers/dispositivos com problema via `pnputil`.

### Privacidade

- **Privacidade**: catálogo de telemetria do sistema com interruptor por item, aplicação em lote e reversão a partir do backup.
- **Segurança**: motor YARA próprio, com regras base e heurística de PE, scripts e persistência. Os alvos são escolhidos pelo usuário e a varredura roda em thread própria.

### Sistema

- **Ajustes**: catálogo baseado em Win11Debloat/otm.bat, com aplicação e reversão por item. Cada valor anterior é gravado em `backups/system_tweaks.json`; reverter devolve o original ou apaga o valor que não existia.
- **Programas**: pacotes da Store marcados como bloatware e o inventário completo de programas instalados, com desinstalação e limpeza de rastros.
- **Rede**: limpeza de cache DNS, ARP, DHCP, Winsock, TCP/IP e perfis Wi-Fi salvos. Tudo é estado que o Windows reconstrói; nenhuma regra de firewall ou senha é alterada.

## Como usar

1. Execute o `ByteClean.exe` e aceite o UAC.
2. Navegue pelo trilho: cada grupo abre suas telas em chips no topo (Limpeza, Armazenamento; Desempenho, Atualizações; Privacidade, Segurança; Ajustes, Programas, Rede).
3. Em cada tela, rode a análise/varredura, marque o que quer tratar e aplique (`Limpar`, `Aplicar tudo`, `Ativar`, `Ativar Modo Jogo`). O que pode ser desfeito tem `Reverter tudo` ou `Desativar`; itens que exigem reinício mostram o aviso `e reinicie para valer`.
4. Confirme antes do que é definitivo: apagar duplicados mantém a primeira cópia; o triturador não passa pela lixeira. Pastas e arquivos do Armazenamento exigem confirmação própria.

## Como compilar

Pré-requisitos: Windows 11 x64, Rust com alvo MSVC e Visual Studio Build Tools (workload C++).

```powershell
cargo build --release
```

O workspace tem dois crates: `voidcore` (lógica, sem UI) e `voidcleaner` (binário `ByteClean`). O executável sai em `target\release\ByteClean.exe`; o `build.rs` embute o manifesto `requireAdministrator` e o ícone.

Para testar a interface sem UAC (só captura visual):

```powershell
$env:BYTECLEAN_TESTE_SEM_ADMIN = "1"
cargo build --release -p voidcleaner
Remove-Item Env:BYTECLEAN_TESTE_SEM_ADMIN
```

Testes da lógica (o binário não é harness de teste porque o manifesto `requireAdministrator` impede o `libtest` de iniciar, erro 740):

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
│  │  ├─ telemetry.rs        catálogo de telemetria
│  │  ├─ tweaks.rs           ajustes do sistema e backup
│  │  ├─ uninstall.rs, bloatware.rs
│  │  ├─ net.rs              cache de rede e perfis Wi-Fi
│  │  ├─ updates.rs          winget e pnputil
│  │  ├─ yara.rs             motor YARA e heurística
│  │  ├─ registry.rs, sys.rs, vendor.rs, ctxmenu.rs
│  │  ├─ gamebar.rs, scanner.rs, job.rs
│  │  └─ lib.rs
│  └─ voidcleaner/           interface egui
│     ├─ src/
│     │  ├─ app.rs           trilho, grupos, segments e roteamento das telas
│     │  ├─ strings.rs       todo o texto visível
│     │  ├─ screens/         cleaner, storage, performance, updates, privacy,
│     │  │                   security, tweaks, programs, network, common
│     │  ├─ theme/           paleta, fontes, estilos, centro visual
│     │  ├─ ui/              widgets e cabeçalhos
│     │  ├─ backdrop.rs      acrílico do DWM
│     │  └─ main.rs          arranque, ícone da janela, MSAA 4x
│     ├─ assets/
│     │  ├─ icon.ico         ícone do exe e da janela
│     │  └─ byteclean.png    ícone deste README
│     └─ build.rs            manifesto e ícone do executável
├─ scripts/                  utilitários PowerShell de QA visual (captura, clique, rolagem)
└─ Cargo.toml                workspace
```

<p align="center">Feito por <a href="https://github.com/w32x">@w32x</a></p>
