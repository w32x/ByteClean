/*
 * VOIDCLEANNER · regras base
 * Subconjunto YARA: texto (nocase/wide/ascii/fullword), hex com curingas,
 * regex, meta, tags e condições booleanas com contadores e filesize.
 */

rule Suspicious_PowerShell_Encoded : high {
    meta:
        description = "PowerShell com comando codificado ou download em memória"
        severity = "high"
    strings:
        $ps = "powershell" nocase
        $enc = "-encodedcommand" nocase
        $enc2 = "-enc " nocase
        $b64 = "frombase64string" nocase
        $iex = "invoke-expression" nocase
        $dl = "downloadstring" nocase
    condition:
        $ps and any of ($enc, $enc2, $b64, $iex, $dl)
}

rule Ransomware_Note_Indicators : critical {
    meta:
        description = "Texto típico de nota de resgate"
        severity = "critical"
    strings:
        $locked = ".locked" nocase
        $enc = "your files have been encrypted" nocase
        $btc = "bitcoin" nocase
        $decrypt = "decrypt" nocase
        $key = "private key" nocase
        $tor = ".onion" nocase
    condition:
        2 of them
}

rule Credential_Dumping_Tools : critical {
    meta:
        description = "Ferramentas ou chamadas de dump de credenciais"
        severity = "critical"
    strings:
        $sekurlsa = "sekurlsa::logonpasswords" nocase
        $mimi = "mimikatz" nocase
        $lsass = "lsass.exe" nocase
        $minidump = "MiniDumpWriteDump"
        $sam = "reg save hklm\\sam" nocase
    condition:
        2 of them
}

rule Reverse_Shell_Indicators : high {
    meta:
        description = "Padrões de shell reverso em scripts"
        severity = "high"
    strings:
        $sh = "/bin/sh"
        $bash = "bash -i" nocase
        $sock = "socket.socket" nocase
        $popen = "subprocess.Popen"
        $nc = "nc -e" nocase
        $devtcp = "/dev/tcp/" nocase
    condition:
        2 of them
}

rule UPX_Packed_Binary : medium {
    meta:
        description = "Binário empacotado com UPX"
        severity = "medium"
    strings:
        $upx0 = { 55 50 58 30 }
        $upx1 = { 55 50 58 31 }
        $sig = "UPX!"
    condition:
        uint16(0) == 0x5A4D and any of them
}

rule Suspicious_Persistence : medium {
    meta:
        description = "Cadeia de persistência via registro ou agendador"
        severity = "medium"
    strings:
        $run = "\\CurrentVersion\\Run" nocase
        $schtasks = "schtasks /create" nocase
        $regadd = "reg add" nocase
        $startup = "\\Startup\\" nocase
        $wmi = "Win32_StartupCommand" nocase
    condition:
        2 of them
}

rule Webshell_Indicators : critical {
    meta:
        description = "Webshell em PHP/ASP com execução de comandos"
        severity = "critical"
    strings:
        $post = "eval($_POST" nocase
        $get = "eval($_GET" nocase
        $cmd = "cmd.exe /c" nocase
        $shell = "shell_exec(" nocase
        $pass = "passthru(" nocase
        $assert = "assert($_" nocase
    condition:
        2 of them
}

rule Crypto_Wallet_Stealer : high {
    meta:
        description = "Coleta de carteiras e seeds"
        severity = "high"
    strings:
        $wallet = "wallet.dat" nocase
        $electrum = "electrum" nocase
        $exodus = "exodus" nocase
        $metamask = "metamask" nocase
        $seed = "seed phrase" nocase
        $priv = "private key" nocase
    condition:
        3 of them
}

rule Hidden_Execution_Chain : high {
    meta:
        description = "Execução oculta com download remoto"
        severity = "high"
    strings:
        $hidden = "-windowstyle hidden" nocase
        $bypass = "executionpolicy bypass" nocase
        $web = "invoke-webrequest" nocase
        $dl = "downloadstring" nocase
        $iex = "invoke-expression" nocase
        $bits = "bitsadmin /transfer" nocase
    condition:
        2 of them
}

rule Base64_Executable_Blob : high {
    meta:
        description = "Blob base64 grande junto de chamada PowerShell"
        severity = "high"
    strings:
        $ps = "powershell" nocase
        $blob = /[A-Za-z0-9+\/]{300,}={0,2}/
    condition:
        $ps and $blob
}

rule Certutil_Dropper : high {
    meta:
        description = "certutil usado para baixar ou decodificar payload"
        severity = "high"
    strings:
        $cert = "certutil" nocase
        $cache = "-urlcache" nocase
        $decode = "-decode" nocase
    condition:
        filesize < 5MB and $cert and any of ($cache, $decode)
}

rule Double_Extension_Executable : medium {
    meta:
        description = "Documento com extensão dupla de executável"
        severity = "medium"
    strings:
        $a = ".pdf.exe" nocase
        $b = ".jpg.exe" nocase
        $c = ".doc.exe" nocase
        $d = ".docx.exe" nocase
        $e = ".txt.exe" nocase
    condition:
        any of them
}

rule Defender_Tampering : high {
    meta:
        description = "Tentativa de desativar o antivírus"
        severity = "high"
    strings:
        $a = "Set-MpPreference" nocase
        $b = "-DisableRealtimeMonitoring" nocase
        $c = "DisableAntiSpyware" nocase
        $d = "Add-MpPreference" nocase
        $e = "ExclusionPath" nocase
    condition:
        2 of them
}
