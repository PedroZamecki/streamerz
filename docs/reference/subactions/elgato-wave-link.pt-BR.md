# Elgato / Wave Link (subações)

Ações para o Elgato Wave Link, o app de mixagem de áudio: mudo e volume de entradas e saídas, configurações e filtros do microfone.

## Mute Microphone

- Classe: subação
- Código: 14001
- Tipo: ElgatoWaveLinkMuteMicrophone
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Silencia ou reativa um microfone no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `microphoneName`, `state`.

## Mute Output

- Classe: subação
- Código: 14002
- Tipo: ElgatoWaveLinkMuteOutput
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Silencia ou reativa uma saída no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `mixerType`, `state`.

## Mute Input

- Classe: subação
- Código: 14003
- Tipo: ElgatoWaveLinkMuteInput
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Silencia ou reativa uma entrada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `inputName`, `mixerType`, `state`.

## Set Filter Bypass State

- Classe: subação
- Código: 14004
- Tipo: ElgatoWaveLinkSetBypassFilterState
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o bypass de um filtro em uma entrada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `inputName`, `mixerType`, `state`.

## Set Filter State

- Classe: subação
- Código: 14005
- Tipo: ElgatoWaveLinkSetFilterState
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o estado de um filtro em uma entrada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `inputName`, `filterId`, `filterName`, `state`.

## Set Output Monitor Device

- Classe: subação
- Código: 14006
- Tipo: ElgatoWaveLinkSetOutputMonitorDevice
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o dispositivo usado para monitorar uma saída no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `deviceName`.

## Get Selected Output

- Classe: subação
- Código: 14007
- Tipo: ElgatoWaveLinkGetSelectedOutput
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Lê a saída selecionada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Set Output Volume

- Classe: subação
- Código: 14008
- Tipo: ElgatoWaveLinkSetOutputVolume
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o volume de uma saída no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `mixerType`, `volume`, `adjustment`.

## Get Output Volumes

- Classe: subação
- Código: 14009
- Tipo: ElgatoWaveLinkGetOutputVolumes
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Lê os volumes das saídas no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Set Input Volume

- Classe: subação
- Código: 14010
- Tipo: ElgatoWaveLinkSetInputVolume
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o volume de uma entrada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `inputName`, `mixerType`, `volume`, `adjustment`.

## Get Input Information

- Classe: subação
- Código: 14011
- Tipo: ElgatoWaveLinkGetInputInformation
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Lê os detalhes de uma entrada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `inputName`.

## Get Microphone Information

- Classe: subação
- Código: 14012
- Tipo: ElgatoWaveLinkGetMicrophoneInformation
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Lê os detalhes de um microfone no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `microphoneName`.

## Set Microphone Gain

- Classe: subação
- Código: 14013
- Tipo: ElgatoWaveLinkSetMicrophoneGain
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o ganho de um microfone no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `microphoneName`, `gain`.

## Set Microphone Output Volume

- Classe: subação
- Código: 14014
- Tipo: ElgatoWaveLinkSetMicrophoneOutputVolume
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o volume de saída de um microfone no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `microphoneName`, `volume`, `adjustment`.

## Set Microphone Balance

- Classe: subação
- Código: 14015
- Tipo: ElgatoWaveLinkSetMicrophoneBalance
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Define o balanço de um microfone no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `microphoneName`, `balance`.

## Get Filter State

- Classe: subação
- Código: 14016
- Tipo: ElgatoWaveLinkGetFilterState
- Categoria: Elgato/Wave Link
- Requisitos: Elgato Wave Link (ainda não conectado)

Lê o estado de um filtro em uma entrada no Elgato Wave Link.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- O tipo guarda estas configurações: `identifier`, `inputName`, `filterId`, `filterName`.
