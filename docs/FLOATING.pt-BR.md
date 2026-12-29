# Chat flutuante

Em **Chat**, escolha **Chat flutuante** ao lado de Opções e ligue **Mostrar sobre outras janelas**.
As mensagens das contas atuais aparecem agora por cima do jogo, inclusive as dos últimos segundos. Você pode fechar a janela
principal para a bandeja. Sair do Streamerz encerra as duas janelas.

1. Escolha uma tela ou deixe Automática. Arraste o chat para movê-lo e arraste uma borda para redimensionar.
   Use Centralizar se perdê-lo de vista.
2. Aperte **Estilo** na janela para mudar a aparência ali mesmo. Veja "Deixe do seu jeito" abaixo.
3. Escolha as plataformas e se mostra eventos, distintivos e avatares. Ocultar comandos pula
   mensagens que começam com `!` ou `/`. Ocultar bots conhecidos reconhece os bots que você configurou e nomes
   comuns de bot. Acrescente outros nomes separados por vírgulas. As linhas na tela acompanham na hora.
4. Aperte **Bloquear** na janela flutuante, ou Ctrl+Shift+F9. Para mudar, abra **Tela e tamanho** e clique no
   botão do teclado ao lado de **Atalho de bloqueio**. Pressione a combinação e salve. Esc cancela a gravação.
   Use a lista para escolher uma tecla à mão ou a borracha para desligar o atalho. Agora os cliques chegam
   ao jogo. Quando a última linha some, não há janela nenhuma. Desbloqueie com o mesmo atalho,
   pela bandeja ou no Chat. A bandeja também mostra ou oculta o chat.

Use um jogo em janela ou sem bordas. Um jogo em tela cheia exclusiva pode cobrir o chat. O Streamerz
nunca carrega código dentro do jogo. Teste com uma gravação antes de entrar ao vivo.

- O Windows consegue pedir às ferramentas de captura compatíveis que deixem o chat de fora. Confira sua prévia.
- O Linux não garante isso. Capture a janela do jogo em vez da tela. O Wayland usa
  a camada de overlay quando existe (KDE, Hyprland, Sway e outros). O GNOME não tem: ali o chat passa
  pelo XWayland, uma janela em tela cheia pode cobri-lo, e ninguém testou isso ainda. No X11 sem um
  compositor há buracos ao redor das linhas, mas nenhuma transparência parcial dentro delas.
- As linhas se parecem com as da página Chat: os mesmos distintivos, emotes (os animados se movem), menções,
  respostas e eventos. As imagens usam o mesmo cache. Se você desligou os emotes animados no Chat, eles
  também ficam parados aqui. Com a economia de memória ligada, o texto entra no lugar das imagens baixadas.
- Enquanto está desbloqueado e vazio, quatro linhas mostram como vai ficar.

## Deixe do seu jeito

Desbloqueada, a janela funciona como uma página do Word: aperte o que quer mudar e as ferramentas dele aparecem em
cima. Tudo muda na hora, sobre o seu chat de verdade, e é salvo quando você solta.

- **Comece de um estilo.** A lista mostra cada um desenhado: Simples, Compacto, Balões, Colunas, Nome em cima, Cartões,
  Janelas dos anos 90, Janelas modernas, Terminal e Letras com contorno. É só o começo: mude o que quiser nele.
- **Aperte um nome, uma mensagem, um alerta, uma resposta, a hora, um emblema ou a caixa.** Você muda a fonte, o
  tamanho, negrito, itálico, sublinhado, maiúsculas, cor, realce, lado e contorno. O nome pode manter a cor de cada
  pessoa.
- **Duas colunas.** Escolha em **Onde fica o nome** e arraste a linha tracejada entre elas: o nome com 30% à direita e a
  mensagem à esquerda no resto, ou de qualquer outro jeito.
- **Caixas.** Borda, cantos, fundo, espaço e uma janela em volta de cada mensagem, com o nome no título.
- **Qualquer ordem.** As setas passam a hora, a plataforma, a foto, os emblemas e o nome uns pelos outros. O olho oculta.
- Puxe um número para os lados, gire a roda sobre ele ou use o mais e o menos.
- Desfazer, refazer e voltar ao estilo original ficam ao lado do estilo.
- **Teste com mensagens novas.** O botão com um mais envia uma inventada, diferente a cada vez: curta, longa, uma
  resposta, um presente, um seguidor. O botão de tocar envia uma atrás da outra até você apertar de novo. Só
  essa janela mostra. **Mensagem de teste**, na página Flutuantes, envia o seu texto, nome, plataforma, cargo ou evento.

As ferramentas ocupam toda a largura da janela, seja qual for. Uma larga mostra tudo em uma ou duas linhas, com palavras
ao lado dos ícones.

Uma janela pequena pega espaço emprestado para as ferramentas e depois volta ao tamanho dela. **Bloquear** guarda tudo.
O mesmo está na página **Flutuantes**, no botão de paleta de cada janela de chat, alertas ou texto.

## Links

Os dois primeiros links de uma mensagem para um clipe ou vídeo da Twitch, YouTube, Spotify, clipe da Kick, TikTok ou
SoundCloud mostram um cartão com a imagem, o título e quem fez. Desligue em uma janela com o botão de link em
**Estilo**. Os sites são escolhidos em **Chat > Opções > Prévias de links**. As imagens guardam o lugar delas enquanto
carregam, então nada pula.

## Em uma recompensa

Para mudar o estilo em uma recompensa, adicione **Estilo do chat flutuante** à ação e escolha um estilo.
Veja [Core / Overlays](reference/subactions/core-overlays.pt-BR.md) para as outras ações e
[Chat flutuante alterado](reference/triggers/core-overlays.pt-BR.md) para os argumentos.
[A ferramenta do MCP](MCP.pt-BR.md#chat-flutuante) também faz tudo isso: um assistente muda o
estilo da janela, envia mensagens de teste, tira uma imagem só dela e desfaz.

## Janelas suas

**Flutuantes**, em Automação, tem uma janela para qualquer outra coisa que você queira sobre o jogo. Aperte **Nova janela**, dê um nome e
escolha o que ela mostra. Qualquer nome serve; um segundo "Chat" vira "Chat 2". As ações lembram a própria janela, então você pode
renomeá-la depois.

- **Chat** ou **Alertas**, com plataformas, pessoas, palavras e estilo próprios. Marque só presentes para uma janela de presentes.
- **Texto** seu. `~goal~` mostra uma global salva e a acompanha.
- **Página web**: qualquer endereço, com zoom, CSS e script seus. Ela começa sem login e esquece tudo quando
  fecha. Não tem câmera, microfone nem acesso ao Streamerz.
- **Overlay do Streamerz**: um dos seus overlays. O Streamerz liga o servidor HTTP para ele.

Desbloqueada, uma página funciona como em um navegador: clique, role e digite nela. A barra a move e as bordas a redimensionam. Aperte
**Bloquear** e os cliques e teclas vão para o jogo. A página fica onde estava, sem a barra em cima; no topo da
tela ela sobe até a borda. Desbloqueie na página Flutuantes, ou com um atalho próprio.

Enquanto você muda uma janela, ela fica ao lado do formulário e mostra cada mudança na hora. Ela também não cobre a pergunta quando
você a exclui. Ela vai para o outro lado quando o
mouse chega perto. Cancelar desfaz tudo.

### Um chat transparente da Twitch, YouTube ou Kick

Cole o endereço do chat destacado. O endereço de um canal da Twitch ou Kick, ou de um vídeo do YouTube, também serve: **Abrir
chat do canal** leva você ao chat dele.

- **Fundo transparente** tira o que a página pinta atrás do texto, também o que ela acrescenta depois, e pede o
  tema escuro dela. Palavras escuras sobre o nada ficam claras, com sombra. Cartões, emblemas e imagens mantêm as cores.
- **Só as mensagens** esconde o cabeçalho, os rankings, os banners e a caixa de escrever enquanto a janela está
  bloqueada. Desbloqueie e eles voltam.
- O **CSS** que você escrever vence tudo isso, e a página.

Páginas web e overlays usam o motor web do sistema: WebKitGTK 4.1 no Linux, WebView2 no Windows. O Streamerz avisa
quando ele falta. Os processos dele só existem enquanto uma janela dessas está aberta. No Linux, som e vídeo em uma página também precisam
dos plugins "good" do GStreamer. Sem eles a página roda sem os dois. Tire o mudo da janela e a linha dela diz qual pacote instalar.
Ações podem controlar qualquer janela pelo nome com
[Controlar janela flutuante](reference/subactions/core-overlays.pt-BR.md).
