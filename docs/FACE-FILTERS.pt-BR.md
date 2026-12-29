# Filtros de rosto

Visuais que seguem o seu rosto numa câmera do OBS: chapéus, óculos, maquiagem, pintura de rosto, animais, efeitos, formas engraçadas,
cores, suas próprias imagens, e nada mais do quarto atrás de você: desfocado, escuro, cinza ou removido, sem tela verde. Funcionam no Windows e no Linux, com o chip gráfico que vem no processador.

Tudo acontece dentro do OBS, no seu computador. Nada sobre um rosto é salvo ou enviado, e nada tenta descobrir quem é, que idade tem
ou qualquer outra coisa sobre a pessoa. O Streamerz só ouve uma palavra, como `smile`, e só quando uma das suas
ações está esperando por ela.

## Configurar

1. Conecte o Streamerz ao OBS deste computador (**Apps de live**) e tenha uma câmera numa cena.
2. Abra **Filtros de rosto** e clique em **Instalar**. O Streamerz mostra onde o complemento vai e pergunta antes. Você pode deixar o OBS aberto até estar pronto para reiniciá-lo.
3. Abra o OBS e clique num visual.

O complemento é um plugin num arquivo próprio (`streamerz-face`, cerca de 7 MB). O OBS funciona do mesmo jeito sem ele, e para removê-lo
apague esse arquivo da pasta de plugins do OBS.

## Usar

- Clique num visual para colocar, e de novo para tirar. Um chapéu entra no lugar de outro chapéu, e o resto fica, então uma coroa,
  óculos escuros e maquiagem combinam.
- **Ajustar** (também no menu do botão direito) tem o tamanho, o lugar, o giro, a opacidade e, em muitos visuais, a cor.
- **Criar o seu** abre um modelo 3D (`.glb`) ou uma imagem (`.png`, `.jpg`) e o coloca num manequim num tamanho que
  serve. Arraste, mude os ajustes e clique em Salvar: ele passa a estar na galeria, em **Seus**. Você também pode soltar
  o arquivo na página, ou começar de qualquer visual (clique com o botão direito nele, **Criar o meu a partir dele**).
- **Pedir a um assistente**, ali também, abre o chat com a tarefa pronta. Você vê o que ele cria na galeria.
- **Compartilhar como arquivo** (clique com o botão direito num dos seus) grava um arquivo `.streamerz`. Para abrir um que alguém mandou, use
  **Criar o seu** ou solte-o na página. Ele diz o que contém antes de qualquer coisa ser guardada.
- **Imagem do OBS**, ali também, coloca uma fonte de imagem do OBS ou um GIF animado em qualquer lugar do rosto.
- **Rostos** é quantas pessoas podem usar ao mesmo tempo, até três.
- **Atrás de você** deixa o quarto desfocado, escurecido, cinza ou removido. Removido significa que aparece ali o que estiver
  embaixo da câmera na cena. Se a placa de vídeo falhar, a imagem inteira é escondida ou desfocada até ela voltar, nunca o seu quarto aparece.
  Mãos e cabelos soltos podem tremular um pouco, mais no escuro.
- Alguns visuais esperam por você: abra a boca para o arco-íris, sorria para os corações, pisque um olho para as estrelas, mande um beijo.
- O OBS salva os visuais que ficam na coleção de cenas. Visuais com tempo terminam no OBS e nunca voltam depois de reiniciar.
- Só no OBS, abra **Painéis > Galeria do Streamerz**, escolha uma câmera e clique num visual ou efeito. **Importar** adiciona os seus.
  Defina atalhos em Configurações, Atalhos. Stream Deck, Streamer.bot e scripts também podem enviar
  [pedidos de fornecedor](https://github.com/PedroZamecki/streamerz-obs/blob/main/docs/PROTOCOL.md).

Para criar um visual seu, veja [Visuais próprios](FACE-LOOKS.pt-BR.md).

## Como ele segue você

| | procura o seu rosto | atraso da sua câmera |
| --- | --- | --- |
| **Automático** | em toda imagem | nenhum, a menos que este computador precise |
| **Sempre exato** | em toda imagem | o tempo que for preciso, até três imagens |
| **Nunca atrasar** | em toda imagem | nenhum: num computador lento demais o visual pode ficar para trás |
| **Mais leve** | 10 vezes por segundo | nenhum: os visuais ficam para trás quando você se mexe |

O visual é desenhado na própria imagem em que o seu rosto foi achado, na live e na prévia. Na maioria dos computadores isso fica pronto
a tempo e nada atrasa. Quando começa a ficar sempre atrasado, sua câmera passa a aparecer uma imagem depois (33 ms a 30 por segundo),
e mais só quando uma não basta. O microfone então espera o mesmo tanto, para os lábios combinarem. A página diz o que está
atrasado agora, e em quantas das últimas imagens seu rosto foi achado. O jeito de seguir é guardado para cada câmera.

**Avançado** tem o maior atraso (0 nunca espera), a suavização, **Partes soltas balançam** (orelhas e auréolas seguem um instante
depois, desligado no começo), qual microfone espera e **Manter a câmera rápida sozinha**. Cada câmera tem os seus, e o
padrão é o certo para quase todo mundo.

## Quando a câmera fica lenta

**Velocidade da câmera** diz quantas imagens por segundo sua câmera entrega e ajuda com as duas causas comuns:

- **O quarto está escuro.** Muitas webcams então tiram menos fotos, para cada uma receber mais luz. **Manter a velocidade** diz
  à câmera para não fazer isso, o que pode deixar a imagem mais escura. Mais luz ajuda mais.
- **O OBS fica para trás.** Depois de uma travada, o OBS pode mostrar a câmera meio segundo atrasada até você abri-lo de novo. **Tirar atraso**
  descarta as imagens que estão esperando.

**Manter a câmera rápida sozinha** faz as duas coisas cada vez que o OBS abre, depois de você aceitar uma vez. Até lá, fica desligado.

## Nas ações

**OBS Studio > Face Filters** tem passos para colocar um visual, tirar, passar para o próximo ou mostrar um por alguns
segundos (para uma recompensa, um presente ou um comando). O visual pode ser uma expressão, então `!face cat` funciona com `%rawInput%`.

Os gatilhos são boca aberta, sobrancelhas levantadas, sorriso, piscada, piscadela esquerda, piscadela direita, beijo, rosto encontrado e rosto perdido. Um
que cita uma câmera faz essa câmera ser seguida sempre que ela aparece, mesmo sem visual nenhum. Os outros ouvem as câmeras com um visual.

Um assistente pode fazer tudo isso pelo [MCP](MCP.pt-BR.md) com `obs_face`.

## Quanto custa

Nada enquanto nada está ligado, enquanto a câmera não aparece ou sem o complemento. Com algo ligado, a placa de vídeo
faz quase tudo: procura o rosto (até 30 vezes por segundo, 15 enquanto você fica parado) e desenha. As imagens
nunca saem dela. O OBS espera uma resposta por no máximo um terço de uma imagem, 10 ms no pior caso. Uma placa sem OpenGL 4.3 ou Direct3D 11 deixa a
busca para uma thread silenciosa do processador, que olha com menos frequência num computador lento ou ocupado.

Medido em dois notebooks com os gráficos dentro do processador, com uma cabeça desenhada se movendo. Cada valor é o que se soma à câmera
sozinha, o do processador sobre todas as suas 12 threads:

| Câmera | Ligado | Processador | Gráficos, cada imagem |
| --- | --- | --- | --- |
| Linux, i7-1355U, 720p, 30 por segundo | óculos escuros | 0.14% | 2.5 a 5.7 ms |
| | o quarto desfocado ou removido | 0.08% | 3.5 ms |
| Linux, 1080p, 60 por segundo | óculos escuros, coroa ou maquiagem | 0.6% | 4 ms |
| | o quarto desfocado ou removido | 0.1% | 1.5 a 3.7 ms |
| Windows, Ryzen 5 5500U, 720p, 30 por segundo | óculos escuros | 0.09% | 4 ms |

Nenhuma imagem chegou atrasada. **Medir** na página mostra quanto custa no seu computador.

## Quando algo dá errado

| | |
| --- | --- |
| Nada aparece | A câmera está na cena que está no ar? Há luz no rosto? Um rosto longe ou virado de lado é mais difícil de achar. |
| Diz que o OBS está sem o complemento | Instale-o e reinicie o OBS. |
| A câmera não está na lista | Ela precisa ser uma fonte de câmera no OBS (Dispositivo de captura de vídeo, ou PipeWire no Linux), não uma janela ou uma placa de captura mostrada como mídia. |
| Um modelo 3D é recusado | Ele diz o motivo: triângulos demais (100.000 no máximo), grande demais (8 MB) ou comprimido. No Blender, exporte como glTF Binary (.glb) sem compressão. O movimento e os ossos próprios dele são ignorados. |
| Treme ou atrasa | Mais luz é o que mais ajuda. Feche o que mantém a placa de vídeo ocupada. |
| "Esta placa de vídeo não consegue separar a pessoa do fundo" | **Atrás de você** precisa de OpenGL 4.3 ou Direct3D 11. |
| O visual escorrega quando você se mexe rápido | Escolha **Automático** ou **Sempre exato** e deixe o maior atraso em **Avançado** em 50 ms ou mais. |
| Seus lábios e sua voz não combinam | **Avançado** diz qual microfone espera junto com a câmera. |
| A câmera está lenta ou atrasada | **Velocidade da câmera**, Verificar. Veja acima. |

## Efeitos de uma vez

Escolha Martelada, Patinho, Torta na cara, Abdução ou Tomate no filtro do OBS, ou defina atalhos para eles no OBS.
Play Face Effect (99794) escolhe uma câmera e um efeito. O tamanho vai de 10 a 300 por cento e a velocidade de 25 a 400 por cento.
Stop Face Effect (99795) encerra o efeito naquela câmera. Use o modelo de chat de BONK ou de patinho para começar.
Para criar seu próprio efeito, veja [Criar um efeito de uma vez](FACE-LOOKS.pt-BR.md#criar-um-efeito-de-uma-vez).
