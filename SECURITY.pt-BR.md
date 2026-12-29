# Segurança

## Relatar um problema

Por favor, não abra uma issue pública para um problema de segurança. Use
[Report a vulnerability](https://github.com/PedroZamecki/streamerz/security/advisories/new) (um relato
privado que só a pessoa mantenedora vê). Diga o que encontrou, como reproduzir e o que isso permitiria fazer. Você
recebe uma resposta em alguns dias, e o crédito na correção, se quiser.

Só a versão mais recente tem suporte: o Streamerz se atualiza sozinho, então as correções chegam a todos.

## O que o Streamerz guarda, e onde

- **Logins** (tokens, cookies) e os segredos que você digita nunca ficam em texto puro no `streamerz.json`. No
  Windows são criptografados para o seu usuário (DPAPI). No Linux vão para o chaveiro (GNOME Keyring,
  KWallet, KeePassXC). Sem um chaveiro eles ficam no arquivo, que só você pode ler.
- **Sair da conta** revoga o login na Twitch, Kick e Google.
- A **conta do Streamerz** usa sessões de dispositivo independentes e revogáveis. A credencial de renovação tem
  um arquivo criptografado próprio e fica só na memória quando a proteção de credenciais do sistema não está
  disponível. As cópias na nuvem contêm apenas os ajustes de tema, idioma e animação. Um dispositivo pode ser
  revogado no painel da conta.
- Os **pacotes do piloto do marketplace** são verificados com chaves de publicador fixadas em
  `assets/marketplace-keys.json` antes da instalação. Pacotes revisados são instalados para renderização local e
  baixados de novo em Meus pacotes. O comando de exportar arquivo é reservado a pacotes criados pela própria pessoa.
- **Servidores**: os servidores WebSocket e HTTP escutam em `127.0.0.1`, a menos que você mude o endereço. Uma
  página de outro site não os alcança (a `Origin` dela é recusada), a não ser que você a liste em Servidores >
  WebSocket. O servidor UDP (desligado por padrão) escuta em todas as interfaces, como o do Streamer.bot, porque
  aparelhos da sua rede enviam para ele: ligue só em uma rede em que você confia.
- Os **relatórios de falha** escondem sua pasta pessoal e nunca contêm logins. Você lê um relatório antes de ele
  ser enviado.
- O **TikTok** usa o seu próprio navegador (Chrome, Chromium, Edge, Brave ou Vivaldi) com um perfil só do
  Streamerz: os cookies do navegador do dia a dia nunca são lidos.
- Importar uma ação que executa um programa mostra qual é e pergunta antes. Plugins rodam em uma sandbox
  WebAssembly.

## O que há neste repositório

Nada privado: nenhum login, nenhum `streamerz.json`, nenhum dado do Streamer.bot. O único client ID no código é o
da Twitch, que é público por definição (o login por dispositivo não precisa de segredo). Os apps da Kick e do
Google são seus, criados uma vez e guardados nas suas configurações.

Isso é verificado, não presumido:

- `dev/scan_secrets.py` lê o que você prepara antes de cada commit (`.githooks/pre-commit`) e, no workflow
  `security`, todas as linhas de todos os commits de todos os ramos. Ele procura tokens, chaves, cookies de
  login, arquivos de configuração e a pasta pessoal de alguém.
- O mesmo workflow roda `cargo audit` no `Cargo.lock` toda semana e em todo pull request.
- `streamerz.json*`, `community.json*`, backups e registros estão no `.gitignore`.

Se você encontrar algo privado no histórico, avise pelo link acima.

## Assinatura de código e integridade do software

O workflow de publicação aceita a assinatura de código para Windows pela [SignPath.io](https://signpath.io) e pela [SignPath Foundation](https://signpath.org). A assinatura só roda quando as credenciais de assinatura do repositório estão configuradas. Sem elas, as versões saem sem assinatura.

Toda versão também traz `SHA256SUMS` e `SHA256SUMS.sig`, uma assinatura Ed25519 sobre a lista de somas. O
atualizador próprio (exe do Windows, AppImage e o programa puro para Linux) só aceita um arquivo cuja soma esteja
em uma lista assinada por uma chave fixada no app (`assets/release-keys.json`: a chave de publicação e uma chave
reserva offline), então um arquivo ou uma página de versão adulterados são recusados. Os repositórios deb, rpm,
Arch e Flatpak são assinados com a chave GPG dos pacotes. Para conferir um arquivo à mão:

```sh
grep -q "$(sha256sum Streamerz-linux-x86_64)" SHA256SUMS && echo listed
base64 -d SHA256SUMS.sig > SHA256SUMS.bin
openssl pkeyutl -verify -rawin -pubin -inkey release-1.pub.pem -in SHA256SUMS -sigfile SHA256SUMS.bin
```

As compilações de publicação rodam em máquinas hospedadas pelo GitHub. Os binários de um pull request são reaproveitados no merge quando a versão e a árvore de código coincidem.
