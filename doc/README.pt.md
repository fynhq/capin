<p align="center">
  <img src="../assets/icon/capin_icon_1024.png" alt="Capin logo" width="160" />
</p>

# Capin

O Capin é uma ferramenta de captura de tela, anotação, fixação, OCR, captura longa e gravação de tela para Windows 10+ e macOS 13+. Um único atalho captura uma região, janela ou elemento; anote na hora, fixe o resultado, copie o texto reconhecido, junte páginas longas ou grave um MP4 — simples, rápido e nativo.

As capturas de janela mantêm a sombra e a margem no estilo do sistema. As capturas de região podem definir o próprio raio de canto e sombra. O aplicativo na bandeja fica em cerca de 5 MB ocioso no Windows 11 (build de release); a memória sobe durante uma captura e volta a estabilizar depois. Tudo é processado localmente — sem upload, sem telemetria.

[English](../README.md) | [中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | Português | [Русский](README.ru.md)

## Instalação

**Windows** — Baixe `Capin_Windows_<arch>_v<version>_setup.exe` na [página de Releases](https://github.com/fynhq/capin/releases) e execute. O instalador instala por usuário e não exige privilégios de administrador; o pacote portátil `..._<arch>_...zip` é extraído em uma pasta e o `Capin.exe` é executado de dentro dela. A compilação não é assinada: se o SmartScreen aparecer, escolha **Mais informações → Executar mesmo assim**.

**macOS** — Baixe o dmg, arraste `Capin.app` para `/Applications` (ou `~/Applications`) e abra o app, não os binários dentro de `Contents/MacOS`. A compilação não é assinada nem notarizada; se o macOS bloquear, remova a marca de quarentena:

```sh
xattr -d -r com.apple.quarantine /Applications/Capin.app
```

A detecção de elementos exige a permissão de Acessibilidade em **Ajustes do Sistema → Privacidade e Segurança**. Após instalar cada nova versão, limpe as permissões antigas no Terminal e autorize novamente no Capin em Ajustes → Geral → Permissões (reinicie o Capin após conceder a gravação de tela):

```sh
tccutil reset Accessibility io.github.fynhq.capin
tccutil reset ScreenCapture io.github.fynhq.capin
```

**Atualização e desinstalação** — As configurações ficam no diretório de dados do usuário; capturas e gravações vão para as pastas Imagens e Vídeos até serem removidas manualmente. Não há atualização automática: no Windows, execute o novo setup sobre a instalação existente (ou substitua a pasta portátil); no macOS, substitua o app, remova a quarentena novamente e autorize de novo. Para desinstalar, use Configurações → Aplicativos no Windows (ou exclua a pasta portátil) e apague o app no macOS. Cada versão inclui `SHA256SUMS`; verifique com `sha256sum -c SHA256SUMS` (no macOS, `shasum -a 256 -c SHA256SUMS`).

## Uso

- **Iniciar uma captura** — clique no ícone da bandeja, use o menu ou pressione o atalho global. Passe o mouse para escolher uma janela ou elemento, use a roda para mudar o nível, arraste uma região ou clique na área vazia da área de trabalho para a tela inteira. Segure Ctrl para o modo janela e clique para anotar; Esc, Cmd/Ctrl+W/Q ou o atalho de captura novamente cancelam; o clique direito confirma uma anotação sem sair.
- **Seleção e anotação** — pressione `R` para alternar livre / 1:1 / 4:3 / 16:9; a lupa mostra a cor e o tamanho em pixels (`Shift` alterna hex/RGB, `C` copia o valor). Anote na sobreposição com retângulo/elipse, setas, marcador, texto, desfoque, selos numerados ou holofote; capturas de região podem redimensionar o quadro de exportação depois e mantêm objetos externos ocultos até ele crescer. Enter copia; Espaço oculta a barra de ferramentas, F1 mostra os atalhos, F5 atualiza apenas a imagem base.
- **Editor** — `Ctrl/Cmd+C/S` copia/salva; os objetos podem ser movidos, redimensionados, copiados/colados, excluídos e reestilizados; clique direito ou Esc sai da ferramenta atual. Fixações aceitam recorte/rotação/inversão; capturas longas aceitam recorte e `Ctrl/Cmd+roda` para zoom, `Espaço+arrastar` para deslocar, `Ctrl/Cmd+0/1` ajustar/100%.
- **Fixações** — sempre no topo, opacidade, zoom suave, rotação, várias fixações, clique atravessa, restauração ao reiniciar, anotação e OCR automático; arraste de áreas vazias ou bordas, Alt+arrastar em qualquer lugar; Esc fecha; `Ctrl/Cmd+C/V/S` copia, cola uma nova fixação e salva a fixação inteira quando nenhum texto está selecionado; F1 mostra os atalhos; o menu de contexto oferece girar, editar, clique atravessa, configurações e fechar; passar o mouse sobre um QR code ou código de barras reconhecido permite abrir ou copiar; o atalho de fixar percorre uma única linha do tempo das capturas e imagens copiadas dos últimos 7 dias (ou pisca a fixação atual).
- **Gravação** — selecione uma região ou passe o mouse por uma janela e clique em gravar; contagem regressiva de 3 segundos, F9 pausa/continua, F10 para; MP4 pelo codificador do sistema (H.265/HEVC preferido, H.264 como alternativa) a 30 fps, sem áudio nem câmera; o cursor é sempre gravado e o destaque de demonstração é configurável; ao parar, um MP4 é salvo e a pasta pode ser aberta.
- **Configurações** — pastas de salvamento, modelo de nome de arquivo, atalhos, iniciar ao entrar, idioma, cor uniforme de anotações, OCR de fixações e cursor/destaque de demonstração da gravação ficam nas Configurações; cores e espessuras de anotação são escolhidas na barra de ferramentas do editor. Todos os dados ficam locais; sem telemetria, serviço em nuvem ou conta.

## Compilar a partir do código-fonte

Requer uma toolchain estável do Rust (1.99+; a CI fixa 1.100.0). `cargo build` e `cargo test` cobrem o núcleo multiplataforma:

```sh
cargo build --release
cargo test
```

As camadas de plataforma Windows/macOS e os pacotes oficiais são compilados pela CI no sistema correspondente.

## Licença

Publicado sob a licença MIT. Consulte [LICENSE](../LICENSE).
