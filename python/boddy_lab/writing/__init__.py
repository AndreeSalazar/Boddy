from ..data import row

def story_rows():
    # Original scenario ingredients, not web literature. Held pairs and characters
    # use distinct names and locations; these are controlled composition tasks.
    names = ["Nora","Ivo","Mara","Teo","Vera","Bruno","Ada","Luz","Rene","Sol","Dario","Lina"]
    places = [("un archivo","an archive"),("un observatorio","an observatory"),("una estación","a station"),("un invernadero","a greenhouse"),("un teatro","a theatre"),("un taller","a workshop"),("un faro","a lighthouse"),("un puerto","a harbour"),("un museo","a museum"),("un refugio","a shelter")]
    motifs = [
        ("un reloj detenido","a stopped clock","anota la hora y compara otros relojes","records the time and checks other clocks"),
        ("una carta sin firma","an unsigned letter","guarda la carta y busca su procedencia","keeps the letter and traces its origin"),
        ("una luz intermitente","a flickering light","revisa el interruptor antes de sacar conclusiones","checks the switch before drawing conclusions"),
        ("una huella reciente","a fresh footprint","mide la huella y observa el suelo","measures the print and examines the ground"),
        ("un mapa incompleto","an incomplete map","contrasta el mapa con las señales del lugar","compares the map with local signs"),
        ("un sonido repetido","a repeated sound","escucha el ritmo y registra su origen","listens to the rhythm and records its source"),
    ]
    for i in range(120):
        held=i>=96
        name=names[(i%4)+8] if held else names[i%8]
        loc=places[(i//4)%2+8] if held else places[(i//8)%8]
        es,en,act,act_en=motifs[(i*7+i//8)%6]
        # Distinct time tags create explicit prompt-specific facts, not hidden IDs.
        hour=6+i%17
        minute=(i*11)%60
        time=f"{hour:02}:{minute:02}"
        group=f"story-{i:03}"
        yield "held" if held else "train",row("paragraph_es",
          f"Escribe una escena breve: {name} entra en {loc[0]} a las {time} y encuentra {es}. Debe investigar sin inventar.",
          f"A las {time}, {name} entra en {loc[0]} y encuentra {es}. Aunque siente curiosidad, {name} {act}. Decide registrar lo comprobado y dejar abierta la explicación hasta conseguir otra pista.",group,"original:python-lab-v1")
        yield "held" if held else "train",row("paragraph_en",
          f"Write a brief scene: {name} enters {loc[1]} at {time} and finds {en}. Investigate without jumping to conclusions.",
          f"At {time}, {name} enters {loc[1]} and finds {en}. Although curious, {name} {act_en}. The next step is to record what is known and leave the explanation open until another clue appears.",group,"original:python-lab-v1")

