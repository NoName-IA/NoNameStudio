import sys, os, time, json, urllib.request, wave, warnings, unicodedata
warnings.filterwarnings("ignore")
# letra.py <pid> <voz.wav mono> <carpeta de modelos> <modelo> [idioma: auto | es | en | ...]
pid, entrada, modelos, nombre = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
idioma_pedido = sys.argv[5] if len(sys.argv) > 5 else "auto"
if os.name == "nt" and pid != "0":
    import threading, ctypes
    def vigilar(pid):
        k = ctypes.windll.kernel32
        h = k.OpenProcess(0x00100000, False, pid)
        if not h:
            os._exit(3)
        k.WaitForSingleObject(h, 0xFFFFFFFF)
        os._exit(3)
    threading.Thread(target=vigilar, args=(int(pid),), daemon=True).start()
try:
    import numpy as np
    from faster_whisper import WhisperModel
except Exception as e:
    print("ERROR No se pudo abrir lo que saca la letra: %s" % e, flush=True)
    sys.exit(2)


def bajar(repo, carpeta, archivos, opcionales=()):
    """Baja los archivos de un modelo de Hugging Face la primera vez, con su avance («MODELO», «BAJANDO hecho
    total», «BAJADO»). `opcionales`: grupos de nombres alternativos (se baja el primero que exista)."""
    base = "https://huggingface.co/%s/resolve/main/" % repo
    os.makedirs(carpeta, exist_ok=True)
    pedidos = [[f] for f in archivos] + [list(g) for g in opcionales]
    for grupo in pedidos:
        if any(os.path.isfile(os.path.join(carpeta, f)) for f in grupo):
            continue
        hecho_grupo = False
        for f in grupo:
            destino = os.path.join(carpeta, f)
            try:
                r = urllib.request.urlopen(base + f, timeout=60)
            except urllib.error.HTTPError as e:
                if e.code == 404 and len(grupo) > 1:
                    continue
                raise
            print("MODELO para sacar la letra (%s)" % f, flush=True)
            with r:
                total = int(r.headers.get("Content-Length") or 0)
                hecho, t = 0, 0.0
                print("BAJANDO 0 %d" % total, flush=True)
                with open(destino + ".parcial", "wb") as o:
                    while True:
                        b = r.read(1 << 16)
                        if not b:
                            break
                        o.write(b)
                        hecho += len(b)
                        if time.time() - t > 0.2:
                            t = time.time()
                            print("BAJANDO %d %d" % (hecho, total), flush=True)
            os.replace(destino + ".parcial", destino)
            print("BAJADO", flush=True)
            hecho_grupo = True
            break
        if not hecho_grupo:
            raise RuntimeError("no se encontró %s" % grupo[0])


def nucleos():
    """Núcleos de verdad del procesador: con los hilos virtuales (Hyper-Threading) los modelos van más lentos."""
    total = os.cpu_count() or 4
    if os.name == "nt":
        try:
            import ctypes
            from ctypes import wintypes
            k = ctypes.windll.kernel32
            largo = wintypes.DWORD(0)
            k.GetLogicalProcessorInformation(None, ctypes.byref(largo))
            buf = ctypes.create_string_buffer(largo.value)
            if k.GetLogicalProcessorInformation(buf, ctypes.byref(largo)):
                tam = 32 if ctypes.sizeof(ctypes.c_void_p) == 8 else 24
                paso = ctypes.sizeof(ctypes.c_void_p)
                n = sum(1 for i in range(0, largo.value, tam) if int.from_bytes(buf.raw[i + paso: i + paso + 4], "little") == 0)
                if 0 < n <= total:
                    return n
        except Exception:
            pass
    return max(1, total // 2) if total >= 8 else total


HILOS = nucleos()
DEPURAR = os.environ.get("NN_LETRA_DEPURAR")
t_inicio = time.time()

# el modelo que escucha (Whisper)
carpeta = os.path.join(modelos, "whisper-" + nombre)
REPOS = {
    "large-v3-turbo": ("mobiuslabsgmbh/faster-whisper-large-v3-turbo", ["config.json", "preprocessor_config.json", "tokenizer.json", "vocabulary.json", "model.bin"]),
    "small": ("Systran/faster-whisper-small", ["config.json", "tokenizer.json", "vocabulary.txt", "model.bin"]),
}
try:
    bajar(REPOS[nombre][0], carpeta, REPOS[nombre][1])
except Exception as e:
    print("ERROR No se pudo bajar el modelo de la letra: %s" % e, flush=True)
    sys.exit(1)

# el modelo que ubica cada letra en el audio (alineación forzada, como WhisperX): uno por idioma
ALINEADORES = {
    "es": "jonatasgrosman/wav2vec2-large-xlsr-53-spanish",
    "en": "jonatasgrosman/wav2vec2-large-xlsr-53-english",
    "pt": "jonatasgrosman/wav2vec2-large-xlsr-53-portuguese",
    "fr": "jonatasgrosman/wav2vec2-large-xlsr-53-french",
    "it": "jonatasgrosman/wav2vec2-large-xlsr-53-italian",
    "de": "jonatasgrosman/wav2vec2-large-xlsr-53-german",
}

try:
    with wave.open(entrada, "rb") as w:
        sr = w.getframerate()
        canales = w.getnchannels()
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0
    if canales > 1:
        audio = audio.reshape(-1, canales).mean(axis=1)
    if sr != 16000:
        try:
            from math import gcd
            from scipy.signal import resample_poly
            g = gcd(16000, sr)
            audio = resample_poly(audio, 16000 // g, sr // g).astype(np.float32)
        except Exception:
            x = np.arange(0, len(audio), sr / 16000.0)
            audio = np.interp(x, np.arange(len(audio)), audio).astype(np.float32)
    # misma fuerza siempre: una voz bajita se entiende peor
    pico = float(np.max(np.abs(audio))) if len(audio) else 0.0
    if pico > 1e-4:
        audio = (audio * (0.9 / pico)).astype(np.float32)
    duracion = max(len(audio) / 16000.0, 1.0)
    # volumen de la voz cada 10 ms (para afinar dónde termina cada palabra)
    marco = 160
    n = len(audio) // marco
    rms = np.sqrt(np.mean(audio[: n * marco].reshape(n, marco) ** 2, axis=1)) if n else np.zeros(1)
    umbral = max(float(np.percentile(rms, 95)) * 0.12, 1e-4)

    def afinar(a, b):
        i, j = int(a * 100), min(int(b * 100), len(rms) - 1)
        if j - i < 3:
            return a, b
        sonando = np.nonzero(rms[i : j + 1] > umbral)[0]
        if len(sonando) == 0:
            return a, b
        a2 = (i + sonando[0]) / 100.0
        b2 = (i + sonando[-1] + 1) / 100.0
        if b2 - a2 < 0.08:
            return a, b
        return round(a2, 3), round(max(b2, a2 + 0.08), 3)

    print("ETAPA", flush=True)
    if DEPURAR:
        sys.stderr.write("TIEMPO antes de cargar %.1f s\n" % (time.time() - t_inicio))
    modelo = WhisperModel(carpeta, device="cpu", compute_type="int8", cpu_threads=HILOS)

    # dónde se canta (detector de voz)
    try:
        from faster_whisper.vad import get_speech_timestamps, VadOptions
        voz = [(r["start"] / 16000.0, r["end"] / 16000.0) for r in
               get_speech_timestamps(audio, VadOptions(min_silence_duration_ms=500, speech_pad_ms=200))]
    except Exception:
        voz = []
    juntos = []
    for a, b in voz:
        if juntos and a - juntos[-1][1] < 1.5:
            juntos[-1] = (juntos[-1][0], b)
        else:
            juntos.append((a, b))
    voz = juntos

    # ---- idioma: se vota con pedazos de toda la canción. El comienzo suele traer voces con efectos o
    # gritos que Whisper confunde (una canción en español salió en islandés), así que un solo pedazo no basta
    if idioma_pedido and idioma_pedido != "auto":
        idioma = idioma_pedido
    else:
        # ventanas de 30 s que empiezan donde hay voz, repartidas por toda la canción
        inicios = []
        for a, b in voz:
            x = a
            while x < b:
                inicios.append(x)
                x += 30.0
        if not inicios:
            inicios = [0.0]
        if len(inicios) > 7:
            inicios = [inicios[int(round(k * (len(inicios) - 1) / 6))] for k in range(7)]
        # primero el medio de la canción (ahí se canta claro; el comienzo suele traer efectos) y después hacia
        # los lados: casi siempre bastan 2 pedazos
        medio = duracion / 2.0
        inicios.sort(key=lambda a: abs(a + 15.0 - medio))
        votos, seguros = {}, []
        for k, a in enumerate(inicios):
            parte = audio[int(a * 16000): int((a + 30.0) * 16000)]
            # cuánta voz hay en la ventana: la que casi no tiene voz pesa poco
            con_voz = sum(max(0.0, min(b, a + 30.0) - max(x, a)) for x, b in voz) if voz else 30.0
            try:
                _, _, todos = modelo.detect_language(audio=parte)
            except Exception:
                continue
            if DEPURAR:
                sys.stderr.write("idioma %.0f s: %s\n" % (a, sorted(todos, key=lambda z: -z[1])[:2]))
            for l, p in todos:
                votos[l] = votos.get(l, 0.0) + p * max(con_voz, 1.0)
            print("AVANCE %d" % int((k + 1) / len(inicios) * 60), flush=True)
            # cada pedazo tarda unos segundos: si 2 ya coinciden con seguridad no hace falta seguir
            seguros.append(max(todos, key=lambda z: z[1])[0])
            if k >= 1:
                orden = sorted(votos.values(), reverse=True)
                if seguros[-1] == seguros[-2] and orden[0] > 0.6 * sum(orden):
                    break
        idioma = max(votos, key=votos.get) if votos else "es"
    print("IDIOMA %s" % idioma, flush=True)

    # frases que Whisper inventa cuando no hay voz (vienen de subtítulos de internet)
    INVENTADAS = ("amara.org", "subtítulos", "subtitulos", "suscríbete", "suscribete", "gracias por ver",
                  "thanks for watching", "thank you for watching", "subscribe", "www.", ".com")
    SUELTAS = ("gracias", "muchas gracias", "música", "musica", "aplausos", "risas", "thank you", "thanks", "music", "applause", "you")
    # letras de otros alfabetos: con el idioma fijo no deberían salir; si salen es ruido
    LATINO = idioma in ("es", "en", "pt", "fr", "it", "de", "ca", "gl", "nl", "pl", "ro", "sv", "da", "no", "fi", "tr", "id", "ms", "vi", "cs", "hu", "sk", "sl", "hr", "et", "lv", "lt", "eu", "af", "sw", "tl")

    def ajeno(texto):
        if not LATINO:
            return False
        letras = [c for c in texto if c.isalpha()]
        if not letras:
            return False
        raras = sum(1 for c in letras if not unicodedata.name(c, "").startswith("LATIN"))
        return raras > len(letras) * 0.3

    # sin cifras: «doscientos» en vez de «200» (como en las letras de verdad, y el alineador solo conoce letras)
    try:
        voc = modelo.hf_tokenizer.get_vocab()
        # solo palabras normales: las fichas especiales (marcas de tiempo «<|1.20|>», idioma…) van después
        # de «<|endoftext|>» y bloquearlas rompe la lectura
        fin = voc.get("<|endoftext|>", 50257)
        sin_cifras = [-1] + sorted(i for t, i in voc.items() if i < fin and any(c in "0123456789%$€£" for c in t))
    except Exception:
        sin_cifras = [-1]

    def leer(parte, desde, avance, hueco=False):
        """Palabras [inicio, fin, palabra, ¿empieza frase?] de un pedazo de la voz que empieza en `desde` s.
        `hueco`: pedazo con voz que la primera lectura dejó sin letra (se lee con 10 s de antes)."""
        # la canción entera va SIN el filtro de voz de Whisper ni hallucination_silence_threshold: en el
        # canto (notas largas, autotune, coros) hacían saltar estrofas enteras. Es la voz separada, así que
        # casi no hay ruido donde inventar, y los inventos se quitan con los filtros de abajo. En los huecos
        # sí va el filtro: recorta lo que no es voz y ahí entiende la estrofa que faltaba.
        # Temperatura 0 sin reintentos: el mismo resultado cada vez y sin volver a leer hasta 5 veces cada
        # pedazo que duda (no mejoraba la letra y era lo que más tardaba)
        extra = {"vad_filter": True, "vad_parameters": {"min_silence_duration_ms": 500, "speech_pad_ms": 300}} if hueco else {}
        segs, _ = modelo.transcribe(parte, language=idioma, beam_size=5, temperature=0.0, word_timestamps=True,
                                    condition_on_previous_text=False, suppress_tokens=sin_cifras, **extra)
        salida, ultimas = [], []
        for s in segs:
            if avance:
                print("AVANCE %d" % (60 + min(540, int((desde + s.end) / duracion * 540))), flush=True)
            texto = s.text.strip().lower()
            if not texto or any(x in texto for x in INVENTADAS) or ajeno(texto):
                continue
            # «¡Gracias!», «Música»… solos: Whisper los inventa en los pedazos sin letra
            if texto.strip("¡!¿?.,… ") in SUELTAS:
                continue
            # casi seguro no es voz: no se entendió y además el modelo duda
            if (s.no_speech_prob > 0.6 and s.avg_logprob < -0.8) or s.avg_logprob < -2.5:
                continue
            # en los huecos (sin el filtro de voz) se pide más seguridad: ahí es donde inventa
            if hueco and s.avg_logprob < -1.0:
                continue
            palabras = [p for p in (s.words or []) if p.word.strip()]
            if len(palabras) == 1 and len(palabras[0].word.strip()) <= 3 and s.avg_logprob < -0.7:
                continue
            # la misma frase más de 3 veces seguidas es un bucle del modelo
            ultimas = (ultimas + [texto])[-4:]
            if len(ultimas) == 4 and len(set(ultimas)) == 1 and s.avg_logprob < -0.6:
                continue
            # «svegna, svegna, svegna…»: el modelo se queda en un bucle. Si casi todo es la misma palabra se
            # descarta; si no, cada palabra repetida seguida queda hasta 4 veces («me puse, me puse» sí se canta)
            claves = [p.word.strip().lower().strip(",.¡!¿?") for p in palabras]
            if len(claves) >= 8 and len(set(claves)) < 0.35 * len(claves):
                continue
            quitar, racha = set(), 0
            for i in range(1, len(claves)):
                racha = racha + 1 if claves[i] == claves[i - 1] else 0
                if racha >= 4:
                    quitar.add(i)
            palabras = [p for i, p in enumerate(palabras) if i not in quitar]
            primera = True
            for p in palabras:
                w = p.word.strip()
                # «Füüüüüü…»: una letra repetida sin fin es un bucle del modelo, no una palabra
                if len(w) > 24 or any(w.lower().count(c) > 6 and c * 5 in w.lower() for c in set(w.lower())):
                    continue
                salida.append([round(desde + p.start, 3), round(desde + p.end, 3), p.word.strip(), primera])
                primera = False
        return salida


    def marca(nombre):
        if DEPURAR:
            sys.stderr.write("TIEMPO %s %.1f s (hilos %d)\n" % (nombre, time.time() - t_inicio, HILOS))

    marca("idioma (%s)" % idioma)
    cache = os.environ.get("NN_LETRA_CACHE")
    if cache and os.path.isfile(cache):
        todas = json.load(open(cache, encoding="utf-8"))
    else:
        todas = leer(audio, 0.0, True)
        if cache:
            json.dump(todas, open(cache, "w", encoding="utf-8"), ensure_ascii=False)
    marca("lectura")
    # Whisper a veces se salta pedazos enteros de una canción larga: donde hay voz y no salió ninguna
    # palabra se vuelve a leer ese pedazo solo
    cubierto = sorted((p[0] - 0.8, p[1] + 0.8) for p in todas)
    huecos = []
    for a, b in voz:
        x = a
        for c0, c1 in cubierto:
            if c1 <= x or c0 >= b:
                continue
            if c0 - x >= 2.5:
                huecos.append((x, c0))
            x = max(x, c1)
        if b - x >= 2.5:
            huecos.append((x, b))
    pedazos = []
    # un hueco de menos de 4 s casi siempre es una sílaba suelta («mar», «eh»): no vale los 15 s de leerlo
    for a, b in [h for h in huecos if h[1] - h[0] >= 4.0]:
        while b - a > 0:
            pedazos.append((a, min(b, a + 20.0)))
            a += 20.0
    for k, (a, b) in enumerate(pedazos):
        # con 10 s de antes: solo, un pedazo suelto de coro Whisper lo toma por el final de un video
        # («¡Suscríbete al canal!»); con lo que venía sonando lo entiende
        a0, b0 = max(0.0, a - 10.0), min(duracion, b + 0.5)
        nuevas = leer(audio[int(a0 * 16000): int(b0 * 16000)], a0, False, hueco=True)
        marca("hueco %.1f-%.1f: %s" % (a, b, " ".join(p[2] for p in nuevas)[:120]))
        todas += [p for p in nuevas if p[0] >= a - 0.3 and p[0] < b + 0.3]
        print("AVANCE %d" % (600 + int((k + 1) / len(pedazos) * 100)), flush=True)
    todas.sort(key=lambda p: p[0])
    if os.environ.get("NN_LETRA_DEPURAR"):
        sys.stderr.write("voz %s | huecos %s\n" % ([(round(a, 1), round(b, 1)) for a, b in voz], [(round(a, 1), round(b, 1)) for a, b in huecos]))

    marca("huecos")
    # ---- alineación forzada: un segundo modelo (wav2vec2, entrenado letra por letra en ese idioma) ubica
    # cada letra de la frase en el audio, cada 20 ms. Whisper solo adivina los tiempos (se corre medio
    # segundo o más en el canto); así cada palabra cae donde de verdad suena
    alineado = 0
    if idioma in ALINEADORES and todas:
        try:
            import torch
            from transformers import Wav2Vec2ForCTC
            torch.set_num_threads(HILOS)
            c_al = os.path.join(modelos, "alinear-" + idioma)
            bajar(ALINEADORES[idioma], c_al, ["config.json", "vocab.json"], [("model.safetensors", "pytorch_model.bin")])
            print("ETAPA2", flush=True)
            red = Wav2Vec2ForCTC.from_pretrained(c_al).eval()
            vocab = json.load(open(os.path.join(c_al, "vocab.json"), encoding="utf-8"))
            vocab = {k.lower(): v for k, v in vocab.items()}
            blanco = red.config.pad_token_id if red.config.pad_token_id is not None else 0
            sep = vocab.get("|")

            def fichas(palabra):
                """Letras de la palabra en el vocabulario del modelo (sin las que no conoce)."""
                out = []
                for c in palabra.lower():
                    if c in vocab:
                        out.append(vocab[c])
                        continue
                    base = unicodedata.normalize("NFD", c)[0]
                    if base in vocab and base.isalpha():
                        out.append(vocab[base])
                return out

            def viterbi(lp, toks):
                """Alineación CTC: para cada ficha, (primer cuadro, último cuadro, prob. media) o None si no cabe."""
                T, S = lp.shape[0], 2 * len(toks) + 1
                if T < len(toks):
                    return None
                est = np.full(S, blanco, dtype=np.int64)
                est[1::2] = toks
                e = lp[:, est]  # T x S
                menos = -1e30
                prev = np.full(S, menos)
                prev[0], prev[1] = e[0, 0], e[0, 1]
                # se puede saltar el blanco entre dos letras distintas
                salto = np.zeros(S, dtype=bool)
                salto[3::2] = est[3::2] != est[1:-2:2]
                atras = np.zeros((T, S), dtype=np.int8)
                for t in range(1, T):
                    a0 = prev
                    a1 = np.concatenate(([menos], prev[:-1]))
                    a2 = np.where(salto, np.concatenate(([menos, menos], prev[:-2])), menos)
                    m = np.stack([a0, a1, a2])
                    k = np.argmax(m, axis=0)
                    atras[t] = k
                    prev = m[k, np.arange(S)] + e[t]
                s = S - 1 if prev[S - 1] >= prev[S - 2] else S - 2
                camino = np.empty(T, dtype=np.int64)
                for t in range(T - 1, -1, -1):
                    camino[t] = s
                    s -= int(atras[t, s])
                res = []
                for i in range(len(toks)):
                    cuadros = np.nonzero(camino == 2 * i + 1)[0]
                    if len(cuadros) == 0:
                        return None
                    res.append((int(cuadros[0]), int(cuadros[-1]), float(np.exp(lp[cuadros, toks[i]]).mean())))
                return res

            # frases: palabras seguidas sin pausas largas, de hasta 20 s
            grupos, g = [], []
            for i, p in enumerate(todas):
                if g and (p[0] - todas[g[-1]][1] > 1.2 or p[1] - todas[g[0]][0] > 20.0):
                    grupos.append(g)
                    g = []
                g.append(i)
            if g:
                grupos.append(g)
            for k, g in enumerate(grupos):
                # la ventana va de un poco antes a un poco después, sin meterse en la frase vecina
                antes = todas[g[0] - 1][1] if g[0] > 0 else 0.0
                despues = todas[g[-1] + 1][0] if g[-1] + 1 < len(todas) else duracion
                a0 = max(antes, todas[g[0]][0] - 1.0, 0.0)
                b0 = min(despues, todas[g[-1]][1] + 1.0, duracion)
                trozo = audio[int(a0 * 16000): int(b0 * 16000)]
                if len(trozo) < 1600:
                    continue
                x = (trozo - trozo.mean()) / (trozo.std() + 1e-7)
                with torch.inference_mode():
                    lp = torch.log_softmax(red(torch.from_numpy(x.astype(np.float32))[None]).logits[0], dim=-1).numpy()
                paso = (len(trozo) / 16000.0) / lp.shape[0]
                toks, dueño = [], []
                for n_p, i in enumerate(g):
                    f = fichas(todas[i][2])
                    if not f:
                        continue
                    if toks and sep is not None:
                        toks.append(sep)
                        dueño.append(None)
                    toks += f
                    dueño += [i] * len(f)
                if not toks:
                    continue
                res = viterbi(lp, np.array(toks, dtype=np.int64))
                if res is None:
                    continue
                for i in g:
                    cuadros = [r for r, d in zip(res, dueño) if d == i]
                    if not cuadros:
                        continue
                    a = a0 + cuadros[0][0] * paso
                    b = a0 + (cuadros[-1][1] + 1) * paso
                    confianza = sum(c[2] for c in cuadros) / len(cuadros)
                    # si el alineador casi no reconoce la palabra o la manda muy lejos de donde la oyó
                    # Whisper, se confía en Whisper
                    if confianza < 0.02 or abs(a - todas[i][0]) > 2.5:
                        continue
                    todas[i][0], todas[i][1] = round(a, 3), round(b, 3)
                    todas[i].append(True)
                    alineado += 1
                print("AVANCE %d" % (700 + int((k + 1) / len(grupos) * 280)), flush=True)
        except Exception as e:
            print("AVISO no se pudo afinar los tiempos: %s" % e, flush=True)
    print("ALINEADAS %d %d" % (alineado, len(todas)), flush=True)
    marca("alinear")

    # palabras sin alinear: Whisper adelanta la palabra que viene tras una pausa; empieza donde suena
    for p in todas:
        if len(p) < 5:
            p[0], p[1] = afinar(p[0], p[1])
    # el orden de la letra manda: una palabra que no se pudo alinear queda entre sus vecinas
    if alineado:
        for i, p in enumerate(todas):
            if len(p) >= 5:
                continue
            antes = todas[i - 1][1] if i > 0 else 0.0
            sig = next((q[0] for q in todas[i + 1:] if len(q) >= 5), None)
            if p[0] < antes:
                d = p[1] - p[0]
                p[0] = antes
                p[1] = antes + d
            if sig is not None and p[1] > sig:
                p[1] = sig
                p[0] = min(p[0], max(antes, sig - 0.2))
            p[1] = max(p[1], p[0])
    else:
        todas.sort(key=lambda p: p[0])
    # el alineador marca dónde termina la letra que reconoce: una vocal cantada larga sigue sonando
    # después; la palabra dura hasta que se apaga la voz (sin pisar la siguiente)
    for i, p in enumerate(todas):
        sig = todas[i + 1][0] if i + 1 < len(todas) else duracion
        j0, j1 = int(p[1] * 100), min(int(sig * 100), len(rms) - 1, int((p[1] + 1.5) * 100))
        k = j0
        while k < j1 and rms[k] > umbral:
            k += 1
        p[1] = round(max(p[1], min(k / 100.0, sig)), 3)
        if i + 1 < len(todas) and p[1] > sig:
            p[1] = sig

    # una palabra corta pegada a la anterior y seguida de una pausa larga casi siempre es el comienzo de
    # la frase que viene («But…», «Y…»): Whisper la deja al final; se pasa justo antes de la siguiente
    for i in range(1, len(todas) - 1):
        p, antes, despues = todas[i], todas[i - 1], todas[i + 1]
        dur = p[1] - p[0]
        if len(p) < 5 and dur < 0.3 and p[0] - antes[1] < 0.08 and despues[0] - p[1] > 1.0 and p[2][:1].isupper():
            todas[i] = [round(despues[0] - max(dur, 0.25), 3), despues[0], p[2], True]
            despues[3] = False
    # líneas cortas como la letra de Spotify: se corta en las pausas, después de una coma o un punto, donde
    # Whisper empieza una frase, y si pasa de 9 palabras
    lineas, linea = [], []
    for p in todas:
        if linea:
            pausa = p[0] - linea[-1][1]
            signo = linea[-1][2][-1:] in ",.;:!?"
            if pausa > 0.7 or p[3] or (signo and len(linea) >= 3) or len(linea) >= 9 or (pausa > 0.35 and len(linea) >= 5):
                lineas.append(linea)
                linea = []
        linea.append(p)
    if linea:
        lineas.append(linea)
    # una palabra sola en su línea, pegada a la anterior, es el final de esa frase («…me / llevaste»)
    juntas = []
    for l in lineas:
        if juntas and len(l) == 1 and l[0][0] - juntas[-1][-1][1] < 0.4 and len(juntas[-1]) < 12:
            juntas[-1] += l
        else:
            juntas.append(l)
    for l in juntas:
        print("LINEA " + json.dumps([q[:3] for q in l], ensure_ascii=False), flush=True)
    print("LISTO", flush=True)
except Exception as e:
    import traceback
    print("ERROR %s" % e, flush=True)
    sys.stderr.write(traceback.format_exc())
    sys.exit(1)
