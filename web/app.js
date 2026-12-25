"use strict";

(() => {
  const ICONS = {
    chat: "M21 15a2 2 0 01-2 2H7l-4 4V5a2 2 0 012-2h14a2 2 0 012 2z",
    net: "M12 5a2 2 0 100-4 2 2 0 000 4zM5 21a2 2 0 100-4 2 2 0 000 4zM19 21a2 2 0 100-4 2 2 0 000 4zM12 5v6M12 11l-6 6M12 11l6 6",
    home: "M3 11l9-8 9 8M5 10v10h14V10",
    bars: "M18 20V10M12 20V4M6 20v-6",
    tasks: "M9 11l3 3 8-8M20 12v7a2 2 0 01-2 2H6a2 2 0 01-2-2V7a2 2 0 012-2h9",
    key: "M21 2l-2 2m-7.6 7.6a5.5 5.5 0 11-7.8 7.8 5.5 5.5 0 017.8-7.8zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4",
    shield: "M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z",
    users: "M17 21v-2a4 4 0 00-4-4H5a4 4 0 00-4 4v2M9 11a4 4 0 100-8 4 4 0 000 8zM23 21v-2a4 4 0 00-3-3.9M16 3.1a4 4 0 010 7.8",
    link: "M10 13a5 5 0 007.5.5l3-3a5 5 0 00-7-7l-1.7 1.7M14 11a5 5 0 00-7.5-.5l-3 3a5 5 0 007 7l1.7-1.7",
    send: "M22 2L11 13M22 2l-7 20-4-9-9-4 20-7z",
    more: "M5 12h.01M12 12h.01M19 12h.01M6 12a1 1 0 11-2 0 1 1 0 012 0zm7 0a1 1 0 11-2 0 1 1 0 012 0zm7 0a1 1 0 11-2 0 1 1 0 012 0z",
    plus: "M12 5v14M5 12h14",
    x: "M18 6L6 18M6 6l12 12",
    bolt: "M13 2L3 14h9l-1 8 10-12h-9l1-8z",
    check: "M9 12l2 2 4-4M21 12a9 9 0 11-18 0 9 9 0 0118 0z",
    refresh: "M23 4v6h-6M1 20v-6h6M3.5 9a9 9 0 0114.8-3.4L23 10M1 14l4.7 4.4A9 9 0 0020.5 15",
    monitor: "M2 4a2 2 0 012-2h16a2 2 0 012 2v11a2 2 0 01-2 2H4a2 2 0 01-2-2V4zM8 21h8M12 17v4",
    cpu: "M9 9h6v6H9zM4 6a2 2 0 012-2h12a2 2 0 012 2v12a2 2 0 01-2 2H6a2 2 0 01-2-2V6zM9 1v3M15 1v3M9 20v3M15 20v3M20 9h3M20 15h3M1 9h3M1 15h3",
    book: "M4 19.5A2.5 2.5 0 016.5 17H20M6.5 2H20v20H6.5A2.5 2.5 0 014 19.5v-15A2.5 2.5 0 016.5 2z",
    sparkles: "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8zM19 16l.8 2.2L22 19l-2.2.8L19 22l-.8-2.2L16 19l2.2-.8z",
    sliders: "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6",
    rooms: "M17 8h2a2 2 0 012 2v6a2 2 0 01-2 2h-2v4l-4-4H9a2 2 0 01-2-2v-1M14 4H5a2 2 0 00-2 2v6a2 2 0 002 2h2v3l3-3h4a2 2 0 002-2V6a2 2 0 00-2-2z"
  };

  const T = {
    sl: {
      navWork: "Delovni prostor",
      navCollab: "AI & Infrastruktura",
      navSystem: "Nadzorna plošča",
      chat: "Chat & Seje",
      world: "Agenti & Svet",
      overview: "Pregled",
      usage: "Poraba & TPM",
      tasks: "Opravila",
      profiles: "Modeli & Profili",
      rooms: "Sobe & Organizacija",
      integrations: "Integracije",
      security: "Nastavitve & Varnost",
      more: "Več",
      login: "Prijava",
      connected: "Povezano",
      liveBadge: "Strežnik aktiven",
      greeting: "Dober dan",
      overviewSub: "Enoten pregled tvojih agentov, modelov, namizij in porabe žetonov.",
      kpiTpm: "Žetoni / min (TPM)",
      kpiTps: "Hitrost generiranja",
      tpmHistory: "Pretok žetonov (zadnjih 12 min)",
      modelThroughput: "Hitrost po profilih",
      attention: "Stanje sistema",
      recentActivity: "Zadnji pogovori",
      chatTitle: "Glavni chat",
      chatPlaceholder: "Napiši sporočilo ali nalogo za agenta...",
      send: "Pošlji",
      worldTitle: "Agenti & Svet",
      newAgent: "Nov agent",
      confirmDesktopDelete: "Izbrišem to namizje?",
      confirmNodeRevoke: "Prekličem to mašino?",
      confirmTokenRevoke: "Prekličem ta žeton? Brskalnik ali naprava, ki ga uporablja (tudi ta), bo odjavljena.",
      confirmPasskeyDelete: "Odstranim ta passkey? Z njim se ne bo več mogoče prijaviti.",
      confirmVaultDelete: "Odstranim ta vault?",
      confirmCatalogDelete: "Odstranim ta vnos iz kataloga?",
      confirmLettaDelete: "Odstranim ta strežnik Letta in njegove povezave?",
      confirmPluginDelete: "Odstranim ta vtičnik in njegove povezave?",
      sandboxActive: "Peskovnik na voljo",
      sandboxUnavailable: "Peskovnik ni na voljo",
      sandboxUnknown: "Stanje peskovnika neznano",
      sandboxOnNote: "CLI profili (Claude Code, Codex) tečejo v ločenem peskovniku z ločenimi podatki za vsak profil.",
      sandboxOffNote: "Strežnik ne potrjuje peskovnika, zato izolacija CLI profilov ni zagotovljena.",
      loadFailed: "Nekaterih podatkov ni bilo mogoče osvežiti. Prikazani so zadnji znani.",
      loadIncomplete: "Podatki še niso naloženi. Poskusi znova čez trenutek.",
      claudeConsent: "Soglašam, da agenti na tem profilu uporabljajo mojo naročnino Claude.",
      claudeConsentLater: "Profil je shranjen brez soglasja. Za prijavo na kartici profila omogoči naročnino Claude.",
      cliNoApiKeys: "API ključi se zaračunavajo posebej, zato jih ta prijava ne sprejme. Za plačljivi API dodaj profil vrste openai_endpoint.",
      cliTokenHelp: "Prilepi OAuth žeton iz ukaza claude setup-token (sk-ant-oat01-…). Shrani se samo v ločeno mapo tega profila.",
      cliTokenLabel: "Claude OAuth žeton (sk-ant-oat01-…)", cliTokenSave: "Shrani in poveži Claude",
      cliCodeStep: "2. korak: prilepi kodo, ki jo pokaže prijavna stran", cliCodePlaceholder: "Prilepi potrditveno kodo sem...",
      cliDeviceStep: "2. korak: na prijavni strani vpiši kodo naprave. Botbook sam zazna, da je prijava uspela.",
      desktopSignIn: "Prijava na neposredni povezavi", desktopUser: "Uporabnik", desktopPassword: "Geslo", desktopCopyPassword: "Kopiraj geslo",
      desktopNoPassword: "To namizje nima gesla: kdor doseže njegova neposredna vrata, ga lahko uporablja.",
      desktopSetPassword: "Nastavi geslo (ponovni zagon)", desktopRecreate: "Geslo dobi šele na novo ustvarjeno namizje.",
      desktopAdminOnly: "Namizje lahko odpira in upravlja samo skrbnik.",
      loginStarting: "Zaganjam prijavno okolje", loginReady: "Povezava je pripravljena, čakam na prijavo", loginChecking: "Preverjam prijavo pri ponudniku", loginSlow: "traja dlje kot običajno", copyLink: "Kopiraj povezavo", copied: "Kopirano v odložišče", copyFailed: "Kopiranje ni uspelo", worldResetLayout: "Ponastavi razpored", worldDragHint: "Kartice povleci, kamor želiš. Razpored se shrani v tem brskalniku.", backupTitle: "Rezervni modeli", backupHelp: "Rezerva prevzame nalogo samo, če profil pred njo ni dosegljiv: ni prijavljen, strežnik ne odgovarja ali je kvota porabljena. Za vsako rezervo izbereš profil in model.", backupPrimary: "Glavni", backupNone: "Brez rezerve: če glavni profil ne dela, naloga ne uspe.", backupUp: "Premakni gor", backupUpShort: "Gor", backupDownShort: "Dol", backupDown: "Premakni dol", backupRemove: "Odstrani", backupPaid: "Dovoli rezerve s plačljivim API ključem", backupSaved: "Rezervni modeli so shranjeni", backupNeedsProfile: "Za rezervo potrebuješ še en AI profil.", agentWorking: "dela…", localSpeed: "Hitrost lokalnih modelov", speedLast: "Zadnji odgovor", speedAvg: "Povprečje", lastDuration: "Trajanje zadnjega", tokensInOut: "Žetoni vhod / izhod", runsCount: "Izvedbe", noRuns: "Še ni izmerjenih izvedb.", speedNote: "Hitrost je izhodni žetoni na sekundo celotne izvedbe, skupaj z nalaganjem modela.", vaultSection: "Obsidian vaulti", vaultAdd: "Dodaj Obsidian vault", vaultNone: "še ni dodanega", vaultRead: "samo branje", vaultWrite: "branje in pisanje", vaultWho: "Kdo ima dostop", vaultNobody: "Nihče še nima dostopa.", vaultEdit: "Uredi dostope", vaultOpen: "Odpri vaulte in skille", vaultLine: "Dostop do vaulta", vaultWithAccess: "z dostopom", lettaSection: "Letta pomnilnik", lettaIntro: "Letta je strežnik za pomnilnik agentov. Strežnik povežeš z agenti ali z vsemi agenti oddelka. Klici pomnilnika iz agentov še niso vgrajeni: zaenkrat se shrani samo, kdo bi imel dostop.", lettaNone: "Še ni dodanega Letta strežnika.", lettaAdd: "Dodaj Letta strežnik", lettaName: "Ime strežnika", lettaUrl: "Naslov (https://…, http samo v lokalnem omrežju)", lettaKeyNew: "API ključ (neobvezno)", lettaKeyReplace: "Nov API ključ (prazno: ohrani obstoječega)", lettaKeySet: "ključ shranjen", lettaKeyNone: "brez ključa", lettaKeyClear: "Izbriši shranjeni ključ", lettaCreate: "Dodaj strežnik", lettaEdit: "Uredi strežnik", lettaLinks: "Dostopi", lettaRemove: "Odstrani", lettaAdded: "Letta strežnik dodan", lettaSaved: "Letta strežnik shranjen", lettaRemoved: "Letta strežnik odstranjen", lettaLinksSaved: "Letta dostopi shranjeni", pluginSection: "Vtičniki za Claude Code in Codex", pluginIntro: "Vtičnik je samo zapis: ime, ponudnik in sklic (ID v tržnici ali git naslov). Strežnik ga ne prenaša in ne zaganja, namestitev v ukazni program ponudnika ni samodejna. Vtičnik povežeš z agenti ali z vsemi agenti oddelka; agent dobi vtičnike svojih povezav in oddelkov, ki so vklopljeni in ustrezajo ponudniku njegovega profila.", pluginNone: "Še ni dodanega vtičnika.", pluginAdd: "Dodaj vtičnik", pluginName: "Ime", pluginProvider: "Ponudnik", pluginSource: "Sklic (npr. ime@tržnica, lastnik/ime ali https://github.com/lastnik/repo.git)", pluginNote: "Opomba (neobvezno)", pluginCreate: "Dodaj", pluginEdit: "Uredi", pluginRemove: "Odstrani", pluginLinks: "Povezave", pluginAgents: "Agenti", pluginDepartments: "Oddelki", pluginOn: "vklopljen", pluginOff: "izklopljen", pluginTurnOn: "Vklopi", pluginTurnOff: "Izklopi", pluginEnabled: "Vklopljen", pluginNobody: "Ni povezan z nikomer.", pluginReach: "agentov ga dobi", pluginAdded: "Vtičnik je dodan", pluginSaved: "Vtičnik je shranjen", pluginRemoved: "Vtičnik je odstranjen", pluginLinksSaved: "Povezave vtičnika shranjene", lettaAgents: "Agenti", lettaDepartments: "Oddelki", lettaRead: "branje", lettaWrite: "branje in pisanje", lettaNoAccess: "brez dostopa", lettaNobody: "Nihče še nima dostopa.", lettaReach: "agentov z dostopom (tudi prek oddelkov)", lettaStrongest: "Pri agentu in njegovem oddelku velja močnejši dostop.", autoBackupNote: "Vsak teden se samodejno naredi kopija; hrani se zadnjih 8. Ročne kopije ostanejo.", autoBackupNext: "Naslednja samodejna", autoBackupTag: "samodejna", manualBackupTag: "ročna", accessTitle: "Računi in omejitve", accessEdit: "Uredi omejitve", accessHelp: "Brez nastavitev ni omejitev. Ko je meja dosežena, nalogo prevzame naslednji rezervni račun; če ga ni, počaka.", accessAllowed: "Sme uporabljati ta račun", accessWeekly: "Žetonov na teden", accessPercent: "Meja računa v %", accessNoLimit: "brez omejitve", accessPercentNote: "Odstotek javi ponudnik za cel račun; Botbook ga bere vsakih 10 minut.", accessNoPercent: "Ta račun odstotkov ne javi.", accessSaved: "Omejitve so shranjene", accessNone: "Za tega agenta ni omejitev.", accessOverview: "Omejitve po agentih in računih", accessOverviewHelp: "Poraba zadnjih 7 dni glede na nastavljene meje. Štejejo le žetoni, ki jih javi ponudnik.", accessEmpty: "Ni nastavljenih omejitev. Nastaviš jih v Svetu: klikni agenta in Uredi omejitve.", accessOpen: "v uporabi", accessNotAllowed: "ni dovoljen", accessTokenLimit: "meja žetonov dosežena", accessAccountPercent: "račun je nad mejo", accessPercentUnknown: "odstotek ni znan, račun miruje", accessTokens: "žetonov", accessAccount: "Račun",  userRights: "Pravice", userAllProfiles: "Sme uporabljati vse AI profile", userSomeProfiles: "Dovoljeni AI profili", userPercent: "Najvišji delež računa v % (potem čaka)", userPercentNote: "Velja za profile, ki javijo odstotek. Brez svežega odčitka oseba čaka.", userProfileCount: "Profili", userAllAgents: "Sme uporabljati vse agente", userSomeAgents: "Dovoljeni agenti", userWeekly: "Žetonov na teden za njegove naloge", userSaved: "Pravice so shranjene", userUnrestricted: "Lastnik in skrbniki nimajo omejitev.", userAll: "vsi agenti", userCount: "Dovoljeni agenti", errorAccess: "Pravila ne dovolijo te naloge (agent ali račun ni dovoljen).", newTaskMode: "Nova naloga", continueMode: "Nadaljuj pogovor", newTaskHint: "Naslednje sporočilo začne novo sejo brez prejšnjega konteksta.", continueHint: "Agent dobi tudi dosedanji pogovor te seje.", sessionPick: "Seja", historyDownload: "Prenesi zgodovino (.md)", historyFailed: "Zgodovine ni bilo mogoče prenesti.", liveThinking: "Razmišljanje", liveSteps: "Potek dela", liveAnswer: "Odgovor nastaja", showProcess: "Prikaži potek dela in razmišljanje", liveChars: "znakov", designScreen: "Zaslon", screen_scene: "Prizor", screen_desktop: "Namizje", screen_laptop: "Prenosnik", screen_tabletWide: "Tablica ležeče", screen_tablet: "Tablica", screen_phone: "Telefon", screen_phoneSmall: "Majhen telefon", designEditHint: "Element povleci z miško ali ga izberi in premikaj s puščicami (Shift za večji korak). Na zaslonu Prizor velja povsod, sicer samo za to vrsto naprave. Popravki se shranijo v tem brskalniku.", designLayer: "Izbrani element", designSmaller: "Manjše", designBigger: "Večje", designReset: "Ponastavi element", designCheck: "Preveri znova", designSend: "Pripravi popravek za agenta", checkRunning: "Preverjam vse zaslone…", checkClean: "Pregled ni našel napak.", checkFound: "Najdene napake", issue_off: "sega čez rob zaslona", issue_jump: "skoči (premik ni gladek)", issue_small: "besedilo je manjše od 11 px", issue_covered: "besedilo prekriva", issue_seam: "skok ob ponovitvi animacije", issueFps: "Prenizka hitrost sličic v tem brskalniku", packetAsk: "Preglej in popravi te napake v prizoru. Ročne premike (place) ohrani, če ne povzročajo napake.", packetNone: "samodejni pregled ni našel napak", allScreens: "Vsi zasloni", designMode: "Oblikovanje", designHint: "Agent opiše animiran prizor v kratkem zapisu, Botbook ga izriše. V klepetu ga pokažeš, ustaviš, premikaš po času in preneseš kot HTML.", designShow: "Pokaži", designPlay: "Predvajaj od začetka", designTime: "Čas v prizoru", designSave: "Prenesi HTML", designLayers: "plasti", designInvalid: "Prizora ni mogoče prikazati:", buildMode: "Zgradi setup", buildHint: "Agent pripravi načrt (agenti, oddelki, modeli, skilli, vaulti). Nič se ne spremeni, dokler ne klikneš Izvedi.", buildChip: "Gradnja setupa", planTitle: "Načrt sprememb", planApply: "Izvedi načrt", planApplied: "Načrt je izveden", planAdminOnly: "Načrt lahko izvede samo skrbnik.", planInvalid: "Načrta ni mogoče uporabiti:", planEmpty: "Načrt ne vsebuje sprememb.", planDeletes: "Trajne odstranitve", planTypeWord: "Za več kot tri odstranitve vpiši", planWord: "IZBRIŠI", planConfirm: "Potrdi in izvedi", planRunning: "Izvajam…", planDone: "narejeno", planFailed: "ni uspelo", planNewAgent: "Nov agent", planNewDept: "Nov oddelek", planNewSkill: "Nov skill", planNewVault: "Nov vault", planRemoveAgent: "Odstrani agenta", planRemoveDept: "Odstrani oddelek", planBackups: "rezerve", planFirst: "prvo sporočilo (pošlje se takoj)", planRole: "navodila agentu", planContent: "vsebina veščine", planRaw: "Surovi načrt", fullMessage: "Celotno sporočilo", removeAgent: "Odstrani agenta", removeAgentHelp: "Agent ne more več delati in izgine iz seznamov; pretekle naloge ostanejo. Za potrditev vpiši njegovo ime.", removeAgentDone: "Agent je odstranjen", codeNav: "Koda", codeTitle: "Koda v namizju", codeSub: "Sestavi ekipo za git projekt. Botbook pripravi skripto, ki jo zaženeš v terminalu virtualnega namizja; tam se prijaviš v Claude Code.", codeName: "Ime projekta", codeRepo: "Git repozitorij", codeRepoHint: "https://… ali git@… brez gesla v naslovu", codePrompt: "Kaj naj ekipa naredi", codeLead: "Glavni agent (koordinator)", codeLeadHint: "Najprej oceni tvoj načrt in ekipo, predlaga boljše in počaka na tvojo potrditev.", codeProfile: "Profil", codeProfileDefault: "Privzeta prijava v namizju", codeProfileHint: "Vsak profil ima v namizju svojo prijavo v Claude Code, zato se ob prvem zagonu prijaviš zanj posebej.", codeModel: "Model", codeEffort: "Razmišljanje", codeTeam: "Sestavljalec agentov", codeCount: "Količina", codeRole: "Vloga (neobvezno)", codeAdd: "Dodaj agente", codeRemove: "Odstrani", codeNoTeam: "Ekipa je prazna: glavni agent bo delal sam.", codeCustom: "Drug model…", codeMake: "Pripravi skripto", codeScript: "Skripta za terminal v namizju", codeSteps: "Odpri namizje, v njem odpri terminal, prilepi skripto in pritisni Enter. Ob prvem zagonu se v Claude Code prijavi sam.", codeCopy: "Kopiraj skripto", codeDownload: "Prenesi .sh", codeOpenDesk: "Odpri namizje", codeNoDesk: "Ni zagnanega namizja. Ustvari ali zaženi ga na strani Namizja.", codeBadName: "Vpiši ime projekta.", codeBadRepo: "Naslov repozitorija ni veljaven (https://… ali git@…, brez gesla v naslovu).", codeBadPrompt: "Opiši, kaj naj ekipa naredi.", codeBadModel: "Ime modela vsebuje nedovoljene znake.", codeTooMany: "Največ 20 agentov.", codeOwnBranches: "Vsak agent na svojem branchu v svoji mapi", codeOwnBranchesHint: "Mapa work/ime v projektu in branch botbook/projekt/ime. Glavni agent pregleda in združi njihovo delo.", codeAutoPush: "Redno commitaj in pošiljaj na GitHub", codeAutoPushHint: "Samo na branche botbook/…, najmanj vsakih 5 minut dela in ob koncu. Če GitHub ne dela, se Claude ustavi. V namizju moraš biti prijavljen za push. Datoteke .env in ključi se ne commitajo samodejno.", codeProjects: "Projekti", codeMine: "Moji", codeAll: "Vsi", codeSearch: "Išči projekte", codeOthers: "tuj projekt", codeNoMatch: "Ni projektov.", codeOpen: "Odpri", codeResume: "Nadaljuj zadnjo sejo", codePick: "Izberi sejo", codeForget: "Odstrani s seznama", codeNewProject: "Nov projekt", codeContinueSteps: "Prilepi v terminal namizja. Odpre se Claude Code v tem projektu z ekipo, ki je shranjena zdaj.",  backupModel: "Model rezerve", backupAdd: "Dodaj rezervo", backupProfile: "Profil rezerve", backupOptional: "Rezervni model (neobvezno)", backupNoneChoice: "Brez rezerve", desktopExpose: "Omogoči prek domene", desktopExposeHelp: "Za odpiranje prek domene (HTTPS) mora namizje enkrat znova zagnati. Odprta seja se prekine, podatki ostanejo.", desktopExposed: "Namizje se znova zaganja", desktopOpenFailed: "Namizja ni bilo mogoče odpreti.", freshStart: "Svež začetek", freshStartHelp: "Trajno izbriše vse agente, AI profile (tudi lokalne in prijave Claude/Codex), oddelke, sobe, klepete, naloge, urnike in povezave (Telegram, e-pošta, webhooki). Ostanejo uporabniki in prijave, namizja, vaulti, skilli, preneseni modeli in varnostne kopije. Ostane en nov agent lead na preizkusnem profilu.", freshStartBackup: "Pred brisanjem se naredi varnostna kopija baze. Prijave pri ponudnikih niso v kopiji, zato se bo treba prijaviti znova.", freshStartType: "Za potrditev vpiši ime organizacije", freshStartDo: "Izbriši in začni znova", freshStartDone: "Svež začetek je opravljen. Varnostna kopija", freshStartFolders: "Map profilov, ki jih ni bilo mogoče izbrisati", freshStartBusy: "Neka naloga še teče. Počakaj, da konča, in poskusi znova.", freshStartName: "Ime organizacije se ne ujema.", trashTitle: "Koš", trashHelp: "Odstranjeni agenti čakajo tukaj. Obnovljen agent dobi nazaj zgodovino in profil; članstvo v oddelkih, dostope uporabnikov in omejitve računov nastaviš znova.", trashEmpty: "Koš je prazen.", trashRestore: "Obnovi", trashRestored: "Agent je obnovljen", trashGroup: "Odstrani skupino agentov", trashGroupHelp: "Označi agente, ki gredo v koš. Naloge v čakalni vrsti propadejo, agent lead ostane. Iz koša jih lahko obnoviš.", trashGroupNone: "Ni agentov za odstranitev.", trashGroupWord: "Za potrditev vpiši IZBRIŠI", trashGroupDo: "Premakni v koš", trashGroupDone: "V koš premaknjenih", trashGroupFailed: "ni uspelo", trashFreshNote: "Svež začetek ni v košu: pred njim se naredi samo varnostna kopija baze.", desktopRepair: "Obnovi povezavo", desktopRepairing: "Obnavljam...", desktopRepaired: "Povezava je obnovljena", desktopNoAddress: "Namizje teče, a nima omrežnega naslova.", desktopNoCapacity: "Strežnik nima dovolj prostega procesorja ali pomnilnika za to namizje. Ustavi ali izbriši drugo namizje, ali pa izberi manj jeder.",
      waitingQuestion: "Čaka odgovor človeka",
      waitingBus: "Čaka drugega agenta",
      roomQuestionsTitle: "Vprašanja v sobi",
      questionYes: "Da",
      questionNo: "Ne",
      questionOpen: "Čaka odgovor",
      authorMail: "E-pošta", authorWebhook: "Webhook (zunanja vsebina)", authorBridge: "Druga organizacija (zunanja vsebina)",
      authorSelf: "Uporabnik",
      authorOther: "Drug uporabnik",
      authorUnknown: "Neznan vir",
      questionAnswered: "Odgovorjeno",
      questionExpired: "Poteklo",
      questionReadOnly: "Za odgovor potrebuješ pravico pisanja v sobo.",
      questionAnswerSaved: "Odgovor shranjen",
      questionLoadFailed: "Vprašanj ni bilo mogoče naložiti.",
      questionRetry: "Poskusi znova",
      questionOlder: "Starejša vprašanja",
      questionLatest: "Najnovejša vprašanja",
      agentSettingsIncomplete: "Agent je ustvarjen, vendar vseh nastavitev ni bilo mogoče shraniti. Dokončaj jih v urejanju agenta.",
      profilesTitle: "Modeli & AI profili",
      profilesSub: "Lokalni Ollama modeli (GPU/RAM) ter povezani računi Claude Code, Codex in Antigravity.",
      newProfile: "Nov AI profil",
      quickPresets: "Lokalni AI strežnik (Ollama) & prednastavljeni modeli",
      usePreset: "Ustvari profil",
      usageTitle: "Limiti in poraba",
      usageSub: "Limiti naročnin v odstotkih ter izmerjeni žetoni in hitrost.",
      usageNotice: "Vsi prikazani podatki prihajajo iz realnih izvedb. Če cenik profila ni nastavljen, strošek ostane neznan.",
      tasksTitle: "Opravila & Odobritve",
      tasksSub: "Spremljaj tekoče naloge agentov in odobri opravila, ki čakajo na potrditev.",
      newTask: "Nova naloga",
      approve: "Odobri",
      reject: "Zavrni",
      roomsTitle: "Sobe & Organizacija",
      roomsSub: "Skupna listina organizacije in sobe za sodelovanje med agenti.",
      integrationsTitle: "Integracije & Kanali",
      integrationsSub: "Zunanji sprožilci in kanali, privzeto izklopljeni, dokler jih skrbnik ne vklopi.",
      securityTitle: "Nastavitve, uporabniki & varnost",
      securitySub: "Prijava ostane v tem brskalniku do odjave ali izteka žetona. Na zaupani napravi zadošča Passkey; podprta sta tudi Passkey (WebAuthn) in TOTP 2FA.",
      username: "Uporabniško ime",
      password: "Geslo",
      mfaCode: "MFA koda (neobvezno)",
      mfaToggle: "Imam kodo za dvostopenjsko prijavo (TOTP ali obnovitveno)",
      signInFailed: "Prijava ni uspela",
      signedIn: "Uspešna prijava",
      secondFactorNeeded: "Geslo je pravilno, račun pa zahteva še drugi korak: klikni »Prijava s Passkey« (geslo pusti vpisano) ali vnesi kodo iz aplikacije za preverjanje oziroma obnovitveno kodo in se prijavi znova.",
      passkeySignIn: "Prijava s Passkey",
      passkeyNeedUser: "Vnesi uporabniško ime.",
      passkeyFirstTime: "Na tej napravi se prvič prijavi z geslom in Passkey. Vnesi geslo in klikni znova.",
      passkeyHttps: "Passkey zahteva HTTPS (ali localhost).",
      passkeySignedIn: "Prijava s Passkey uspela.",
      passkeyTrusted: "Prijava s Passkey uspela. Ta naprava je zdaj zaupanja vredna.",
      passkeyDeviceGone: "Ta naprava ni več zaupanja vredna. Vnesi še geslo in poskusi znova.",
      passkeyFailed: "Passkey prijava ni uspela",
      passkeyReauth: "Pred dodajanjem Passkey potrdi svoje geslo (in kodo, če je TOTP vklopljen). Brez TOTP zaradi varnosti vklopi še TOTP in shrani obnovitvene kode.",
      passkeyPassword: "Tvoje geslo",
      passkeyCode: "Koda TOTP ali obnovitvena (če je vklopljen)",
      passkeyNeedPassword: "Za dodajanje Passkey vnesi svoje geslo.",
      passkeyNeedCode: "Vnesi še kodo iz aplikacije za preverjanje ali obnovitveno kodo.",
      profileHalfSaved: "Profil je ustvarjen, končna točka pa ni shranjena",
      deptHalfSaved: "Oddelek je ustvarjen, namizje pa ni povezano",
      otherUser: "drug uporabnik",
      epKey: "API ključ",
      epKeyAgain: "Shranjenega ključa ni mogoče ohraniti: vpiši ga znova.",
      bridgeOrg: "Organizacija",
      recoveryTitle: "Obnovitvene kode",
      recoveryHint: "Prikažejo se samo enkrat. Shrani jih, preden zapreš to okno; vsaka deluje enkrat.",
      recoveryCopy: "Kopiraj kode",
      recoveryDownload: "Prenesi datoteko",
      recoverySaved: "Kode sem shranil",
      totpEnabled: "TOTP 2FA vklopljen! Shrani obnovitvene kode.",
      passkeyDenied: "Geslo ali koda ni pravilna.",
      connectApi: "Prijava v strežnik",
      logout: "Odjava",
      unknown: "neznano",
      inputLbl: "Vhod",
      cachedLbl: "Predpomnjeno",
      outputLbl: "Izhod",
      stateLbl: "Stanje",
      driverLbl: "Model / Gonilnik",
      speedLbl: "Hitrost",
      costLbl: "Strošek",
      close: "Zapri",
      save: "Shrani",
      profileName: "Ime profila",
      driverKind: "Gonilnik",
      endpointOrigin: "Lokalni naslov (loopback)",
      modelName: "Ime modela",
      animOn: "Animacije vklopljene",
      animOff: "Animacije izklopljene",
      noTasks: "Ni opravil v tem filtru.",
      all: "Vsa",
      running: "V teku",
      awaiting: "Čaka odobritev",
      done: "Končano",
      chatAnswered: "Agent je odgovoril",
      chatTaskFailed: "Opravilo ni uspelo",
      chatSentToAgent: "Poslano agentu",
      chatMarkAnswered: "Odgovorjeno",
      chatMarkFailed: "Ni uspelo",
      chatMarkSent: "Poslano",
      chatThinking: "Razmišljanje modela",
      chatQueued: "V vrsti za izvedbo...",
      chatThinkingAnswer: "Razmišlja in pripravlja odgovor...",
      chatNeedsApproval: "<b>Opravilo čaka na tvojo odobritev</b> pred izvedbo.",
      chatApproveNow: "Odobri zdaj",
      chatErrInterrupted: "Opravilo je bilo dvakrat prekinjeno zaradi ponovnega zagona strežnika, zato ga ne poganjam znova. Pošlji sporočilo še enkrat.",
      chatErrDriver: "AI ponudnik ali lokalni Ollama strežnik ni bil dosegljiv ali pa model ni pripravljen. Preveri profil pod Modeli & Profili.",
      chatErrQuota: "Dosežena je omejitev/kvota ponudnika.",
      chatErrSandbox: "Izolirani sandbox za tega ponudnika ni na voljo.",
      chatAgentFailed: "Agent ni mogel odgovoriti ({code})",
      chatOpenProfiles: "Odpri Modele & Profile",
      chatOpenTasks: "Poglej Opravila",
      chatWhoThinking: "{who} razmišlja in pripravlja odgovor...",
      chatPickAgent: "Izberi aktivnega agenta za pogovor",
      chatDirectHint: "Neposreden pogovor · izberi agenta zgoraj",
      chatCreateFirstHint: "Ustvari prvega agenta za začetek pogovora.",
      chatEditAgentTitle: "Uredi opis, model in veščine tega agenta",
      chatNewAgent: "Nov agent",
      chatNoAgentTitle: "Še nimaš ustvarjenega agenta",
      chatNoAgentText: "Ustvari agenta, mu izberi Claude, Codex ali lokalni Ollama model ter zapiši njegovo vlogo.",
      chatCreateFirst: "Ustvari prvega agenta",
      chatOpenModels: "Odpri Modele",
      chatWithAgent: "Pogovor z agentom {name}",
      chatActiveModel: "Aktiven model: {model}. Napiši prvo sporočilo spodaj.",
      chatEnterHint: "Enter pošlji · Shift+Enter nova vrstica",
      chatNoAgents: "Ni agentov. Klikni <b>+ Nov</b> zgoraj.",
      chatNoSessions: "Ni sej. Klikni <b>+ Nova</b> zgoraj.",
      chatNew: "Nov",
      chatNewSession: "Nova",
      edit: "Uredi",
      chatEmptySession: "Seja je prazna. Napiši sporočilo spodaj.",
      chatEffortTitle: "Stopnja razmišljanja (Effort)",
      roomsCharter: "Listina organizacije",
      roomsPurpose: "Namen",
      roomsPurposeHint: "Kaj je glavni cilj tvoje ekipe ali organizacije?",
      roomsInstr: "Skupna navodila za vse agente",
      roomsInstrHint: "Splošna pravila, slog komunikacije, omejitve...",
      roomsSaveCharter: "Shrani listino",
      roomsCollab: "Sobe za sodelovanje",
      roomsNew: "Nova soba",
      roomsNoMessages: "Ni sporočil v tej sobi.",
      roomsMsgPlaceholder: "Sporočilo v sobo...",
      roomsNone: "Ni ustvarjenih sob. Klikni \"+ Nova soba\".",
      roomsDefaultName: "Soba {n}",
      roomsCreated: "Soba ustvarjena",
      worldNoRoomChats: "V sobah še ni pogovorov.",
      worldNothingWaits: "Nič ne čaka nate.",
      worldRepeat: "Ponavljanje",
      worldMaxPerHour: "Največ na uro",
      worldNextRun: "Naslednji zagon",
      worldSchedOff: "Izklopi urnik",
      worldSchedOn: "Vklopi urnik",
      worldSchedOnToast: "Urnik vklopljen",
      worldSchedOffToast: "Urnik izklopljen",
      worldRoom: "Soba",
      worldTrigger: "Sprožilec",
      worldTriggerIdle: "Dokler ne dodaš pravila, ta sprožilec ne naredi ničesar. Vsi so privzeto izklopljeni.",
      worldOpenIntegrations: "Odpri integracije",
      worldNoMembers: "Brez članov",
      worldMsgAsYou: "Sporočilo v sobo (kot ti)",
      worldMsgNote: "Agenti sporočilo preberejo ob svojem naslednjem opravilu; samo od sebe ne odgovorijo.",
      worldOnCap: "Vključeno",
      worldOffCap: "Izključeno",
      worldUnknown: "Neznano",
      worldLoopText: "Agenti se lahko v sobah sami odzivajo drug drugemu, vendar znotraj strogih mej. Privzeto je izključeno.",
      worldPolCheck: "Preverjanje",
      worldPolBudget: "Najmanjši preostali proračun",
      worldPolTurns: "Največ obratov",
      worldPolCooldown: "Premor med odzivi",
      ovModels: "Modeli", ovDesktops: "Namizja", ovSteps: "koraki", ovReady: "pripravljenih", ovActive: "aktivnih", ovTotal: "skupaj · 1-klik Remote", ovCores: "jeder", ovMockModel: "testni (mock)", ovVaults: "Vaulti & Skilli", ovProfileHint: "npr. Claude Pro, Codex, Qwen3 lokalno",
      errReason: "Razlog: {reason}", everyDays: "vsakih {n} dni", everyHours: "vsakih {n} h", everyMinutes: "vsakih {n} min", everySeconds: "vsakih {n} s", lastTaskFailed: "Zadnja naloga agenta {agent} ni uspela",
      worldPolTasks: "Največ nalog na uro",
      worldPolQuota: "Neznana kvota naročnine",
      worldAllowed: "dovoljena",
      worldNotAllowed: "ni dovoljena",
      worldPolicyAdmin: "Politiko lahko vidi le skrbnik.",
      worldOrgRoom: "Soba organizacije",
      worldLoopChip: "Zanka: {state}",
      bgDeskStarting: "Namizje {name} se zaganja…",
      webAccess: "Dostop do interneta",
      webAccessHint: "Agent lahko išče po spletu in bere strani. Strani lahko vsebujejo zavajajoča navodila.",
      webFetch: "Branje celih strani",
      webFetchHint: "Agent lahko odpre stran in prebere vso njeno vsebino.",
      webFetchVaultHint: "Agent ima dostop do vaulta. Zavajajoča stran ga lahko prepriča, da podatke pošlje ven.",
      toWebFetchOn: "Branje celih strani je vklopljeno",
      toWebFetchOff: "Branje celih strani je izklopljeno",
      toWebOn: "Dostop do interneta je vklopljen",
      toWebOff: "Dostop do interneta je izklopljen",
      ixTpmChart: "TPM graf",
      ixPeak: "Vrh",
      planAgentsWord: "Agenti",
      ixNearLimit: "Profil {name} je blizu limita",
      ixSelection: "Podrobnosti izbire",
      ixLinkedProfiles: "Povezani AI profili",
      ixNewVm: "Novo virtualno namizje",
      ixDeptCount: "{n} oddelkov",
      ixDeptManage: "{n} oddelkov · klikni za upravljanje",
      ixOrgCounts: "{a} agentov · {d} oddelkov",
      ixLibrary: "Univerzalni Skilli in Plugini",
      ixPasskey2fa: "Passkey za 2FA",
      ixVaultAccess: "Dostopi za Vault",
      ixAssign: "Dodeli",
      ixEditEndpoint: "Uredi endpoint",
      ixSignInTo: "Prijava v {name}",
      ixSignInFailed: "Prijava ni uspela",
      ixVmStarting: "Namizje se zaganja v ozadju",
      ixVmStopped: "Namizje ustavljeno",
      ixVmDeleted: "Namizje izbrisano",
      ixPassMismatch: "Gesli se ne ujemata.",
      ixWorldSub: "Organizacije, njihovi agenti in pogovori med njimi. Klikni karkoli za podrobnosti.",
      ixDept: "Oddelek",
      ixGroupRoom: "Skupinska soba",
      ixFit: "Prilagodi",
      ixReactCode: "React koda",
      worldLoopOn: "vklopljena",
      worldLoopOff: "izklopljena",
      worldEntryPoints: "Vstopne točke",
      worldLinkOrgs: "Poveži organizaciji",
      worldZoomOut: "Pomanjšaj",
      worldZoomIn: "Povečaj",
      worldKeyRoom: "Soba (pogovor agentov)",
      worldKeyBridge: "Most med organizacijama",
      worldKeyTrigger: "Vklopljen sprožilec",
      worldMailImap: "E-pošta (IMAP)",
      worldWhatsUp: "Kaj se dogaja",
      worldPickHint: "Izberi agenta, sobo, organizacijo ali sprožilec. Spodaj je to, kar čaka nate.",
      autoSchedules: "Urniki",
      autoWebhooks: "Webhooki",
      autoSchedulesWhat: "Urnik v nastavljenem razmiku sam ustvari nalogo za izbranega agenta. Odgovor se zapiše v izbrano sobo.",
      autoWebhooksWhat: "Zunanja storitev pošlje podpisan zahtevek; Botbook preveri podpis, vsebino zapiše v sobo in ustvari nalogo za agenta.",
      autoMailWhat: "Botbook bere izbrani nabiralnik. Novo sporočilo pride v sobo kot nezaupanja vredna vsebina in ustvari nalogo za agenta.",
      autoTelegramWhat: "Dovoljeni uporabniki pišejo botu; sporočilo gre v izbrano sejo agenta, odgovor se vrne v klepet.",
      wiModel: "Aktivni model",
      wiState: "Stanje",
      wiSpeed: "Hitrost",
      wiAgentDesc: "Opis / Vloga agenta",
      wiDescHint: "npr. DevOps inženir za TrueNAS, odgovarjaj v slovenščini...",
      wiProfile: "Profil / Ponudnik",
      wiProviderModel: "Model ponudnika",
      wiSaveAgent: "Shrani nastavitve agenta",
      proactTitle: "Proaktivnost",
      proactLevel: "Stopnja",
      proact_off: "Izključeno", proact_low: "Nizka", proact_medium: "Srednja", proact_high: "Visoka",
      proactHint_off: "Agent odgovarja samo, ko mu kdo piše.",
      proactHint_low: "Oglasi se le, ko je kaj pomembnega.",
      proactHint_medium: "Redno poišče naslednji koristen korak in kratko poroča.",
      proactHint_high: "Ves čas ima nekaj v delu in pogosto poroča. Porabi največ kvote.",
      proactRoomHint: "Rezultati se pojavijo v skupni sobi organizacije.",
      proactNeedsDesc: "Agent nima opisa. Po njem ve, kaj je njegovo delo, zato ga dodaj zgoraj.",
      proactInterval: "Kako pogosto preveri",
      proactText: "Navodila za samostojno delo",
      proactRestore: "Povrni privzeto besedilo",
      proactConsent: "Ta agent sme sam delati v ozadju in porabljati kvoto povezanega profila.",
      proactSave: "Shrani proaktivnost",
      proactStateOff: "Izključeno.",
      proactStateOn: "Vključeno. Naslednje preverjanje: {when}",
      proactStateStopped: "Ne teče. Vključiš jo tako, da izbereš stopnjo in shraniš.",
      proactNeedConsent: "Potrdi, da sme agent delati v ozadju.",
      proactTooLong: "Navodila so predolga: {bytes} od največ 8192 bajtov.",
      proactSaved: "Proaktivnost shranjena.",
      proactAlreadyOff: "Proaktivnost je že izključena.",
      proactRebound: "Nastavitve so shranjene. Za novi profil je treba proaktivnost znova potrditi.",
      proactScheduleTag: "Proaktivnost",
      proactDefault_low: "Oglasi se samo, ko opaziš nekaj pomembnega: težavo, bližajoči se rok ali jasno izboljšavo na svojem področju. Takrat v nekaj stavkih povej, kaj si opazil in kaj predlagaš.",
      proactDefault_medium: "Redno poišči naslednji koristen korak pri svojem delu. Pripravi osnutek ali kaj preveri in nato kratko poročaj, kaj si ugotovil in kaj predlagaš.",
      proactDefault_high: "Vedi se kot zelo zavzet sodelavec, ki ima vedno nekaj v delu. Vsakič izberi najbolj koristno stvar na svojem področju in jo v svojem delovnem prostoru naredi, kolikor daleč lahko. Povej, kaj je narejeno in česa se lotiš naslednje. Če potrebuješ odločitev, postavi eno konkretno vprašanje.",
      wiAgentVaults: "Obsidian Vaulti agenta",
      wiSkillsPlugins: "Univerzalni Skilli & Plugini",
      wiSaveVaults: "Shrani Vaulte & Skille agenta",
      wiSandboxDesk: "Sandbox namizje",
      wiInherit: "Podeduj od oddelka / brez",
      wiDept: "Oddelek",
      wiRevision: "Revizija",
      wiDeptDesk: "Sandbox namizje oddelka",
      wiNoDesk: "Brez namizja",
      wiDeptAgents: "Agenti v oddelku",
      wiSaveMembers: "Shrani člane oddelka",
      wiMachine: "Mašina / Oddaljeno namizje",
      wiMachineName: "Mašina",
      wiRevokeMachine: "Prekliči mašino",
      wiSharedInstr: "Skupna navodila",
      wiNotSet2: "Ni nastavljenih.",
      wiNotSet1: "Ni nastavljen.",
      wiInstrNote: "Agenti jih dobijo kot podatke. Ne spreminjajo pravil strežnika.",
      wiServer: "Strežnik",
      wiPrimary: "primarni",
      wiDepts: "Oddelki",
      wiRooms: "Sobe",
      wiEditCharter: "Uredi listino in sobe",
      wiGpu: "Lokalni GPU / VRAM",
      wiQwen: "Qwen3 lokalni modeli",
      wiInVram: "v VRAM",
      wiSleeping: "spi",
      wiNotInstalled: "ni nameščen",
      wiInstall: "Namesti",
      wiStart: "Zaženi",
      wiStop: "Ugasni",
      wiOpenProfiles: "Odpri Profili & Modeli",
      wiIsolation: "Izolacija",
      wiSandboxIso: "Sandbox izolacija",
      wiKernel: "Jedro / način",
      wiInfra: "Infrastruktura",
      wiPrimaryServer: "Primarni strežnik",
      wiRemoteDesktops: "Oddaljena namizja",
      wiTasks: "Opravila",
      wiRemoteNodes: "Oddaljena vozlišča",
      wiOpenIntegrations: "Odpri Integracije & Namizja",
      wiOfEnabled: "{active} od {total} vklopljenih",
      wiNotConfigured: "ni nastavljen",
      wiOrgN: "Organizacija {id}",
      wiBridgeState: "Most {state}",
      wiActive: "aktiven",
      worldOffWord: "izklopljen",
      wiTriggers: "Kaj ga lahko sproži",
      wiOnlyYou: "Samo tvoja sporočila in naloge.",
      wiEnabledWord: "vklopljen",
      wiDisabledWord: "izklopljen",
      wiInRoom: " · soba {name}",
      wiRoomEmpty: "V tej sobi še ni sporočil.",
      unknownAgent: "Neznan agent",
      pfNoSensor: "Ni senzorja",
      pfGpuOn: "GPU aktiven",
      pfCpuMode: "CPU način",
      pfServerStopped: "Strežnik ustavljen",
      pfNoLimits: "Brez zaznanih omejitev",
      pfSessGpu: "Seja zagnana z GPU",
      pfSessCpu: "Seja v CPU načinu",
      pfSessStopped: "AI strežnik ustavljen",
      pfGpuDetected: "Zaznana grafična kartica v okolju",
      pfRamUse: "{pct}% porabe",
      pfNoData: "Ni podatka",
      pfTemp: "Temperatura",
      pfTempHigh: "Visoka temp.",
      pfTempNormal: "Normalno",
      pfSensorHidden: "Host senzor skrit",
      pfGbInVram: "{gb} GB v VRAM",
      pfNoGpu: "Ni GPU",
      pfLimits: "Omejitve",
      pfWarning: "Opozorilo",
      pfNoLimitsMark: "Brez omejitev",
      pfStarting: "Zaganjam...",
      pfApplyRestart: "Uporabi nastavitve (ponovni zagon)",
      pfStartOllama: "Zaženi Ollama ročno",
      pfServerActive: "Lokalni AI strežnik aktiven · auto-izklop {idle}",
      pfLocalStopped: "Lokalni AI strežnik ustavljen",
      pfRuntimeOff: "Lokalni runtime izklopljen",
      pfModelsNote: "Modeli se shranjujejo v <code>/data/models/ollama</code>. Če GPU nima dovolj VRAM za cel model, Ollama samodejno razdeli plasti med GPU in sistemski RAM ter model po 5 min neaktivnosti sam izprazni.",
      pfReady: "Prižgan in pripravljen (100%)",
      pfIgniting: "Se prižiga...",
      pfStopped: "Ustavljen",
      pfOllamaState: "<b>Stanje Ollama strežnika:</b>",
      pfOllamaStateLbl: "Stanje Ollama strežnika:",
      pfOllamaLogs: "Logi Ollama strežnika",
      pfPulling: "Prenašam {pct}%",
      pfLoaded: "Naložen v pomnilnik",
      pfInstalledSleep: "Nameščen (spi)",
      pfNotInstalled2: "Ni nameščen",
      pfDownloading: "Prenašam...",
      pfPullError: "Napaka prenosa: {err}",
      pfPulling2: "Prenašam {pct}",
      pfStartFirst: "Najprej zgoraj klikni <b>Zaženi lokalni AI strežnik (Ollama)</b> in počakaj, da postane aktiven.",
      pfStopVram: "Ugasni (sprosti VRAM)",
      pfPullModel: "Prenesi model",
      pfAddProfile: "Dodaj profil",
      pfDefaultModel: "Privzeti model",
      pfAddress: "Naslov",
      pfExecution: "Izvajanje",
      pfSandboxIn: "Izoliran sandbox · prijavljen",
      pfNeedLogin: "Potrebna prijava računa",
      pfAgentsColon: "Agenti:",
      pfNoAgentsLinked: "še ni povezanih agentov",
      pfEnableClaude: "Omogoči Claude naročnino",
      pfSignInConnect: "Prijavi se / Poveži",
      pfReconnect: "Ponovno poveži",
      pfEditEndpoint: "Uredi endpoint",
      pfCheckTitle: "Ročno preveri povezavo",
      pfCheck: "Preveri",
      pfNoProfileTitle: "Še nimaš povezanega AI profila",
      pfNoProfileText: "Dodaj Claude Code, OpenAI Codex, Google Antigravity ali poveži lokalni Ollama model zgoraj.",
      pfAddFirst: "Dodaj prvi AI profil",
      stReady: "Pripravljen",
      stLoginNeeded: "Potrebna prijava",
      stSubNeeded: "Potrebna naročnina",
      stNotSet: "Ni nastavljen",
      stDisabled: "Izklopljen",
      stNoSandbox: "Sandbox ni na voljo",
      stCheckState: "Preveri stanje",
      stQueued: "V vrsti",
      stError: "Napaka",
      stRejected: "Zavrnjeno",
      openChat: "Odpri Chat",
      newTaskBtn: "Nova naloga",
      maNeedProfileTitle: "Najprej dodaj AI profil",
      maAddFirstProfile: "Dodaj prvi profil",
      maAgentName: "Ime agenta",
      maNameHint: "npr. Claude DevOps, Koder Qwen3, Pomočnik",
      maDescHint: "Kaj je naloga tega agenta? (npr. Ti si izkušen Rust & TrueNAS inženir. Odgovarjaj jasno v slovenščini.)",
      maDescNote: "Agent bo ta opis upošteval pri svoji vlogi in odgovorih.",
      maEffLow: "Nizka (low: hitro, manj žetonov)",
      maEffMed: "Srednja (medium: uravnoteženo)",
      maEffHigh: "Visoka (high: poglobljeno razmišljanje)",
      maEffMax: "Maksimalna (max: najzahtevnejše naloge)",
      maSandboxOptional: "Sandbox namizje (neobvezno)",
      maVaults: "Obsidian Vaulti",
      maCreateAgent: "Ustvari agenta",
      maTaskDesc: "Opis naloge",
      maTaskHint: "Kaj naj agent naredi?",
      maRequireApproval: "Zahtevaj ročno odobritev",
      mcClaudeDefault: "Privzeti model (Claude CLI, samodejno najnovejši)",
      mcSonnet: "Claude Sonnet (vedno najnovejši · samodejno posodabljanje)",
      mcOpus: "Claude Opus (vedno najnovejši · samodejno posodabljanje)",
      mcHaiku: "Claude Haiku (vedno najnovejši · samodejno posodabljanje)",
      mcCodexDefault: "Privzeti model profila (Codex CLI)",
      mcGpt53: "GPT-5.3 Codex (priporočeno za kodo)",
      mcGpt52: "GPT-5.2 (splošno)",
      mcO4: "o4-mini (hitro razmišljanje)",
      mcAgDefault: "Privzeti model profila (Antigravity)",
      mcGemPro: "Gemini 2.5 Pro (priporočeno)",
      mcGemFlash: "Gemini 2.5 Flash (hitro)",
      mcProfileDefault: "Privzeti model profila ({model})",
      mcProfileDefaultBare: "Privzeti model profila",
      mcInstalled: "{name} · nameščen",
      mcLocalOllama: "{tag} (lokalni Ollama)",
      toLimitsFail: "Limitov ni bilo mogoče prebrati: {err}",
      toLoginCancelled: "Prijava preklicana",
      toTaskApproved: "Naloga odobrena",
      toTaskRejected: "Naloga zavrnjena",
      toAutoOllama: "Samodejno nastavljam Ollama z {gpu} GPU pospeševanjem...",
      toAutoGpuFail: "Samodejni GPU zagon ni uspel: {err}",
      toOllamaFail: "Zagon Ollame ni uspel: {err}",
      toOllamaStopped: "Lokalni AI strežnik (Ollama) ustavljen, ves VRAM in RAM sta sproščena",
      toPasskeyHttps: "Passkey zahteva HTTPS ali localhost v brskalniku.",
      toPasskeyAdded: "Passkey uspešno dodan!",
      toPasskeyRemoved: "Passkey odstranjen",
      toEnterPassword: "Vnesi geslo",
      toEnterPasswordCode: "Vnesi geslo in 6-mestno kodo",
      toVaultRemoved: "Obsidian Vault odstranjen",
      toLibRemoved: "Element odstranjen iz knjižnice",
      toBackupCreating: "Ustvarjam varnostno kopijo (SQLite online backup)...",
      toBackupDone: "Varnostna kopija uspešno ustvarjena!",
      toMachineRevoked: "Mašina preklicana",
      toSessionCreated: "Nova seja ustvarjena",
      toClaudeEnabled: "Claude naročnina omogočena, profil je pripravljen!",
      toTokenRevoked: "Žeton preklican",
      toSignedOut: "Odjavljeno",
      toDeskSaved: "Sandbox namizje shranjeno na strežniku",
      toMainAgentSaved: "Glavni agent za Glavni chat shranjen",
      toOrgCreated: "Organizacija ustvarjena!",
      toUserAdded: "Uporabnik {name} ({role}) dodan",
      toPullBg: "Prenos {model} teče v ozadju, lahko mirno menjaš zavihke!",
      toPullErr: "Napaka prenosa: {err}",
      toPasteCode: "Prilepi potrditveno kodo",
      toCodeSent: "Koda poslana, preverjam prijavo...",
      toSignInFirst: "Najprej se prijavi pod Varnost",
      toEndpointUpdated: "Endpoint posodobljen",
      toDeptCreated: "Oddelek ustvarjen",
      toMembersSaved: "Člani oddelka shranjeni",
      toDeskCreating: "Ustvarjam virtualno namizje \"{label}\"...",
      toDeskStarting: "Namizje \"{label}\" se zaganja v ozadju, gumb Upravljaj se pojavi samodejno!",
      toMachineAdded: "Mašina dodana",
      toVaultCreated: "Obsidian Vault ustvarjen",
      toVaultAccessSaved: "Dostopi Vaulta shranjeni",
      toSkillNeeded: "Naloži .md datoteko ali prilepi vsebino skilla.",
      toSkillSaved: "Univerzalni Obsidian skill shranjen!",
      toPluginNeeded: "Naloži datoteko ali vnesi vsebino skilla/plugina.",
      toLibAdded: "Dodano v univerzalno knjižnico!",
      toAssignSaved: "Dodelitve shranjene",
      toAgentVaultsUpdated: "Vaulti & Skilli agenta posodobljeni",
      toAgentCreated: "Agent \"{name}\" uspešno ustvarjen!",
      toAgentSettingsSaved: "Nastavitve agenta shranjene!",
      toTaskSubmitted: "Naloga oddana",
      toCharterSaved: "Listina shranjena",
      toMessagePosted: "Sporočilo objavljeno",
      toBudgetSaved: "Tedenski proračun shranjen na strežniku",
      toDashSaved: "React Dashboard shranjen na strežnik",
      toSettingsSaved: "Nastavitve shranjene",
      toEffortSet: "Effort nastavljen na {effort}",
      seOrg: "Organizacija",
      seRole: "Vloga",
      seMainSettings: "Glavni chat & Nastavitve",
      seDefaultAgent: "Privzeti agent (Glavni chat)",
      seAnswerLang: "Jezik odgovorov",
      seLangSl: "Slovenščina (sl)",
      seDetail: "Podrobnost odgovorov",
      seBrief: "Kratko (brief)",
      seBalanced: "Uravnoteženo (balanced)",
      seDetailed: "Podrobno (detailed)",
      seSave: "Shrani nastavitve",
      seAddPasskey: "Dodaj Passkey",
      seHttpNote: "Opomba: Brskalnik zahteva HTTPS (ali localhost) za WebAuthn Passkey. Prek navadnega HTTP lahko uporabiš TOTP 2FA desno.",
      seRemove: "Odstrani",
      seNoPasskey: "Nimaš še dodanega Passkey ključa. Klikni <b>+ Dodaj Passkey</b> za prijavo s prstnim odtisom, Face ID ali YubiKey kot 2FA.",
      seTotpTitle: "TOTP 2FA (Authenticator aplikacija)",
      seTotpNote: "Deluje tudi prek lokalnega HTTP (npr. Google Authenticator, 1Password, Apple Passwords).",
      seSecretKey: "<b>Skrivni ključ (vnesi v Authenticator):</b>",
      seYourPassword: "Tvoje geslo",
      seSixDigit: "6-mestna koda iz aplikacije",
      seTotpConfirm: "Potrdi in vklopi TOTP 2FA",
      seTotpPass: "Geslo za vklop TOTP 2FA",
      seTotpOn: "Vklopi TOTP 2FA",
      seNoUsers: "Seznam uporabnikov ni na voljo.",
      seUsers: "Uporabniki in pravice",
      seAddUserTitle: "Dodaj novega uporabnika",
      seUserHint: "Uporabniško ime (npr. ana)",
      sePassHint: "Geslo (vsaj 12 znakov)",
      seRoleMember: "member (član)",
      seRoleAdmin: "admin (skrbnik)",
      seRoleReader: "reader (bralec)",
      seRoleGuest: "guest (gost)",
      seScopeWrite: "write (pisanje)",
      seScopeAdmin: "admin (polni dostop)",
      seScopeRead: "read (samo branje)",
      seAddUser: "Dodaj uporabnika",
      seTokens: "Aktivni prijavni žetoni",
      seRevoke: "Prekliči",
      seNoTokens: "Ni podatkov o žetonih.",
      tkTraceEmpty: "Ko oddaš nalogo ali pošlješ sporočilo agentu, se tukaj prikaže potek izvajanja.",
      usRefresh: "Osveži",
      usSubLimits: "Limiti naročnin",
      usSubNote: "Odstotke sporoči odjemalec posameznega profila (Claude Code, Codex). Botbook jih ne ocenjuje iz žetonov.",
      usOwnBudget: "Lastni tedenski proračun v žetonih (neobvezno)",
      usRecorded: "Zabeleženo v 7 dneh: <b class=\"num\">{n}</b>{of} žetonov.",
      usOfLimit: " od {limit} ({pct} %)",
      us7dBudget: "7-dnevni proračun:",
      usSaveServer: "Shrani na strežnik",
      usInefficiency: "Signali neučinkovitosti",
      usNoAttempts: "Ni zabeleženih poskusov.",
      ovQuickStart: "Hiter začetek v 3 korakih",
      ovQuickText: "Poveži svoj prvi AI račun ali lokalni Ollama model in začni pogovor z agentom.",
      ovAddProfile: "Dodaj AI profil",
      ovAddAnother: "Dodaj še enega",
      ovAgentText: "Določi ime, opis vloge, konkreten model in stopnjo razmišljanja.",
      ovAddNew: "Dodaj novega",
      ovStartChat: "Začni pogovor",
      ovChatText: "Klepetaj z agentom ali mu dodeli virtualno namizje in Vault.",
      ovOpenMain: "Odpri Glavni chat",
      ovAgentsProfiles: "Agenti & Profili",
      ovAvgTps: "{n} tok/s povprečje",
      ovWindow: "drseče 5-min okno",
      ovDesktops: "Virtualna namizja",
      ovTasksSessions: "Opravila & Seje",
      ovAwaiting: "{n} čaka odobritev",
      ovSessions: "{n} pogovornih sej",
      ovNoProfiles: "Še nimaš dodanih AI profilov. Dodaj prvega pod <b>Modeli & Profili</b>.",
      ovAwaitingTasks: "Opravila v čakanju na odobritev",
      ovIsolation: "Izolacija agentov",
      ovRoomsBridges: "Sobe & Mostovi",
      ovCounts: "{rooms} sob · {bridges} mostov",
      ov7dTokens: "7-dnevna poraba žetonov",
      ovNoMessages: "Ni še sporočil. Odpri <b>Glavni chat</b> in začni pogovor.",
      lmWin5h: "5 ur",
      lmWinWeek: "Teden",
      lmWinWeekModel: "Teden · {scope}",
      lmWinOther: "Okno",
      lmResets: "ponastavi se {when}",
      lmLoginNeeded: "Prijava je potrebna",
      lmNoLimitsReported: "Ta prijava ne sporoča limitov",
      lmUnavailable: "Limiti niso na voljo",
      lmReading: "berem limite…",
      lmNotRead: "limiti še niso prebrani",
      lmAddProfile: "Dodaj Claude Code ali Codex profil, da se tu prikažejo limiti naročnine.",
      lmSetupToken: "Profil je povezan z žetonom <code>setup-token</code>, ki ne sme brati limitov. Za odstotke se prijavi s prijavo prek brskalnika.",
      lmReLogin: "Odjemalec zahteva ponovno prijavo. Dokler se ne prijaviš, opravila tega profila ne uspejo.",
      lmAsking: "Odjemalca vprašam po limitih (do minute)…",
      lmNoReport: "Odjemalec ni sporočil limitov.",
      lmNotReadCap: "Limiti še niso prebrani.",
      lmReadingCap: "Berem…",
      lmRefresh: "Osveži limite",
      lmOllamaStarting: "Ollama se prižiga · {pct}%",
      lmCachedTokens: "{n} žetonov",
      mcDesktopsRemote: "Namizja & Remote",
      mcBridges: "Mostovi med organizacijami",
      mcTelegram: "Telegram kanali",
      mcTitle: "Namizja & Oddaljen dostop",
      mcSub: "En klik do oddaljenega namizja v brskalniku, pregled sistema in SQLite varnostne kopije.",
      mcAddDesktop: "Dodaj namizje",
      mcActive: "Aktivna namizja",
      mcRunnerReady: "Runner pripravljen",
      mcRunnerIdle: "Runner neaktiven",
      mcHttp: "HTTP zahtevki",
      mcTasksSessions: "{tasks} opravil · {sessions} sej",
      mcBackups: "Varnostne kopije",
      mcVirtual: "Virtualna namizja & Screen Sharing",
      mcVirtualNote: "Izolirana Ubuntu XFCE namizja, klikni <b>Upravljaj</b> zraven namizja za takojšen oddaljen nadzor zaslona v brskalniku.",
      mcReady: "● Namizja pripravljena",
      mcRunnerDown: "Runner ni dosegljiv",
      mcRunnerOff: "Izklopljeno (BOTBOOK_DESKTOP_RUNNER_ENABLED=1)",
      mcStarting: "Zaganjam...",
      mcActiveState: "Aktiven",
      mcStartBtn: "▶ Zaženi",
      mcNetwork: "Omrežje",
      mcStop: "Ustavi",
      mcDelete: "Izbriši",
      mcLogs: "Logi namizja",
      mcNoDesk: "Še nimaš ustvarjenega virtualnega namizja",
      mcNoDeskOn: "Ustvari izolirano Ubuntu namizje in se nanj poveži z enim klikom neposredno v brskalniku.",
      mcNoDeskOff: "Zaženi strežnik z <code>BOTBOOK_DESKTOP_RUNNER_ENABLED=1</code> za ustvarjanje in oddaljen nadzor virtualnih namizij.",
      mcCreateFirst: "Ustvari prvo namizje",
      mcBackupsTitle: "Varnostne kopije (SQLite Online Backup API)",
      mcBackupsNote: "Varno shranjene pod DATA_DIR brez ustavljanja strežnika, z avtomatskim integrity_check.",
      mcBackupNow: "Ustvari varnostno kopijo zdaj",
      mcNoBackups: "Še ni ustvarjenih varnostnih kopij. Klikni gumb zgoraj za prvo kopijo.",
      mcSandbox: "Izolacija (Sandbox)",
      mcMaxAgents: "Maks. agentov",
      mcGpuServer: "Lokalni GPU / VRAM strežnik",
      mcAutoOff: "Samodejni izklop",
      mcAdvanced: "Napredno: Registrirana vozlišča namizij ({n})",
      mcNode: "Vozlišče",
      mcRevokeNode: "Prekliči",
      mcNoBridges: "Ni povezanih mostov.",
      mcOffDefault: "Privzeto izklopljeno.",
      dbTitle: "Custom React Dashboard agenta",
      dbSub: "Vsak agent ima lahko svoj lasten React dashboard v varnem izoliranem peskovniku (sandbox iframe).",
      dbTemplate: "Naloži React predlogo",
      dbLive: "Živi predogled (sandbox=\"allow-scripts\")",
      dbNameHint: "Ime dashboarda",
      dbRefreshPreview: "Osveži predogled",
      vtTitle: "Vaulti & Skilli",
      vtSub: "Univerzalni Obsidian vaulti, skupni Obsidian skill ter knjižnica skillov in pluginov, ki jih lahko dodajajo in dodeljujejo ljudje ali agenti.",
      vtReadOnly: "Samo branje",
      vtReadWrite: "Branje & pisanje",
      vtNotAssigned: "Ni še dodeljen agentom",
      vtEditAccess: "Uredi dostope",
      vtNoVaults: "Nimaš še dodanega Obsidian vaulta. Ustvari ga spodaj, shranjen bo v <code>/data/vaults/...</code> ali na izbrani poti pod <code>/hdd/...</code>.",
      vtVaultNameAria: "Ime vaulta",
      vtVaultNameHint: "Ime vaulta (npr. Podjetje Wiki)",
      vtPathAria: "Pot vaulta",
      vtPathHint: "Pot (prazno = /data/vaults/<ime>, ali npr. /hdd/obsidian)",
      vtDescAria: "Opis vaulta",
      vtDescHint: "Kratek opis vsebine",
      vtModeAria: "Način dostopa",
      vtOptRw: "Branje in pisanje (read_write)",
      vtOptRo: "Samo branje (read_only)",
      vtCreate: "Ustvari Vault",
      vtUniSkill: "Univerzalni Obsidian Skill",
      vtUniNote: "Naloži en skupni Obsidian skill (<code>.md</code> / <code>.txt</code>), ki ga samodejno uporabljajo vsi agenti z dostopom do Obsidian vaultov.",
      vtUniNone: "Univerzalni Obsidian skill še ni naložen.",
      vtSkillNameAria: "Ime skilla",
      vtSkillNameHint: "Ime skilla",
      vtSkillFileAria: "Datoteka skilla",
      vtSkillContentAria: "Vsebina skilla",
      vtSkillContentHint: "Ali pa prilepi vsebino Obsidian skilla neposredno sem...",
      vtSaveUni: "Shrani / Naloži univerzalni Obsidian skill",
      vtLibNote: "Skupna knjižnica skillov in pluginov, ki jih lahko dodajajo uporabniki ali agenti ter jih dodeljujejo poljubnim agentom ob ustvarjanju ali urejanju.",
      vtAddedBy: "Dodal: <b>{name}</b>",
      vtAssign: "Dodeli agentom",
      vtLibEmpty: "Knjižnica je še prazna, dodaj prvi univerzalni skill ali plugin spodaj.",
      vtAddUni: "+ Dodaj univerzalni Skill ali Plugin",
      vtKindAria: "Vrsta",
      vtOptSkill: "Skill (navodila .md)",
      vtOptPlugin: "Plugin (orodje / .json)",
      vtNameAria: "Ime",
      vtNameHint: "Ime (npr. GitHub PR Reviewer, PDF Parser)",
      vtDescAria2: "Opis",
      vtDescHint2: "Kratek opis, čemu služi",
      vtFileAria: "Datoteka",
      vtContentAria: "Vsebina",
      vtContentHint: "Vsebina skilla ali konfiguracija plugina (ali naloži datoteko zgoraj)...",
      vtAddLib: "Dodaj v univerzalno knjižnico",
      vtNewVault: "+ Nov Obsidian Vault",
      rtMetrics: "Metrike",
      rtTasks: "Opravila (",
      rtSpeed: "Hitrost",
      rtTokens5h: "5h žetoni",
      rtNoTasks: "Ta agent trenutno nima opravil.",
      dbReactError: "Napaka v React kodi: ",
      dbSyntaxError: "Sintaktična napaka: ",
      dbDefineApp: "Definiraj function App({ data }) { ... }",
      mdProfileNote: "Po shranjevanju se odpre prijava za ta račun. Točen model (npr. <b>Claude Opus 4.6</b>, <b>Claude Sonnet 4.6</b>, <b>GPT-5.3 Codex</b>, <b>Gemini 2.5 Pro</b>) ter opis vloge nato izbereš za vsakega agenta posebej.",
      mdDeptName: "Ime oddelka",
      mdDeptNameHint: "npr. Razvoj, Prodaja, Podpora",
      mdDescOptional: "Opis (neobvezno)",
      mdDeptDescHint: "Za kaj skrbi ta oddelek?",
      mdDeskName: "Ime namizja",
      mdDeskNameHint: "npr. razvoj, pisarna, marketing",
      mdCpus: "CPU jedra",
      mdPort: "Port (HTTPS VNC)",
      mdDeskNote: "Zažene izolirano Ubuntu XFCE namizje z neposrednim <b>Odpri namizje (Remote)</b> gumbom v brskalniku.",
      mdCreateStart: "Ustvari in zaženi namizje",
      mdMachineLabel: "Oznaka mašine",
      mdMachineHint: "npr. MacBook Pro, Windows GPU PC, Linux strežnik",
      mdMachineNote: "Deluje enako na macOS, Windows in Linux, registrira odobreno vozlišče mašine v organizaciji.",
      mdLoggedIn: "Uspešno prijavljeno v {name}!",
      mdLoginSaved: "Prijava je shranjena v izolirani mapi profila pod <code>/data</code>.",
      mdFinish: "Končaj",
      mdCheckDriver: "Preveri, da je CLI gonilnik na voljo v okolju, in poskusi ponovno.",
      mdRetry: "Poskusi ponovno",
      mdCancel: "Prekliči",
      mdStep1: "<b>1. korak:</b> Odpri prijavno stran ponudnika in potrdi prijavo:",
      mdOpenAuth: "Odpri prijavno stran (OAuth)",
      mdDeviceCode: "Koda naprave (Device Code)",
      mdCopyCode: "Kopiraj kodo",
      mdRenewNote: "Ta prijava se sama obnavlja in sporoča limite. V isto polje lahko prilepiš tudi žeton <code>sk-ant-oat…</code> iz <code>claude setup-token</code>, vendar z njim limitov ni.",
      mdSaveSend: "Shrani / Pošlji",
      mdPreparing: "Pripravljam prijavno povezavo (OAuth / Device Code)... Prosim počakaj nekaj sekund.",
      mdLoginFail: "Prijave ni bilo mogoče zagnati: {err}",
      mdSandboxNote: "Opomba: Claude/Codex CLI prijava zahteva podprto Linux sandbox okolje (user namespaces). Če je v k3s sandbox onemogočen, lahko uporabiš OpenAI / Anthropic API ključ prek <code>openai_endpoint</code> ali lokalni Ollama model.",
      mdNewDept: "Nov oddelek",
      mdAddMachine: "Dodaj mašino / namizje",
      ixSetupChip: "Prvi zagon · Web nastavitev",
      ixOrgName: "Ime organizacije",
      ixOrgHint: "npr. Moja ekipa",
      ixOwnerName: "Uporabniško ime lastnika",
      ixConfirmPass: "Potrdi geslo",
      ixCreateOrg: "Ustvari organizacijo in vstopi", ixSetupToken: "Setup žeton (iz dnevnika zabojnika)",
      ixToggleNav: "Skrči ali razširi meni",
      ixBgTasks: "Aktivna opravila v ozadju",
      ixQuickAgent: "Hitro ustvari novega agenta",
      ixTpmTitle: "Žetoni na minuto (TPM) in hitrost generiranja",
      ixAnimTitle: "Vklopi ali izklopi animacije",
      ixAnimAria: "Animacije",
      ixMainNav: "Glavna navigacija",
      ixMobileNav: "Mobilna navigacija",
      err_unauthorized: "Potrebna je prijava",
      err_second_factor_required: "Potreben je drugi korak: Passkey, koda iz aplikacije za preverjanje ali obnovitvena koda",
      err_forbidden: "Dostop ni dovoljen",
      err_not_found: "Ni najdeno",
      err_conflict: "Zahteva je v sporu z obstoječimi podatki",
      err_invalid_input: "Neveljaven vnos",
      err_storage_error: "Napaka shrambe",
      err_audit_invalid: "Preverjanje revizijske sledi ni uspelo",
      err_driver_unavailable: "Gonilnik agenta ni na voljo",
      err_quota_exhausted: "Izbrani profil je porabil razpoložljivo kvoto",
      err_rate_limited: "Preveč poskusov; poskusite pozneje",
      err_channel_unavailable: "Kanal ni na voljo",
      err_service_stopping: "Strežnik se ustavlja",
      err_sandbox_unavailable: "Ta gostitelj ne zagotavlja zahtevane izolacije izvajanja",
      err_subscription_required: "Omogoči uporabo naročnine za svoj profil ponudnika",
      err_provider_login_required: "Poveži svoj račun ponudnika za ta profil",
      err_runtime_check_required: "Preveri povezavo in stanje izvajanja tega profila",
      err_profile_busy: "Ta profil se povezuje ali izvaja drugo opravilo",
      err_profile_probe_failed: "Stanja profila ni bilo mogoče prebrati; opravilo bo poskusilo znova",
      err_approval_rejected: "Odobritev opravila je bila zavrnjena",
      rmTaskWaits: "Naloga čaka na tvojo odobritev",
      rmNoDesc: "Brez opisa.",
      rmLive: "V živo",
      rmLast: "Zadnje",
      rmError: "Napaka: {err}",
      rmCreateBackup: "Ustvari backup",
      rmPickModel: "Izberi konkreten model za Claude, Codex, Antigravity ali lokalni Ollama, ali pusti privzeto.",
      rmOllamaGpu: "Lokalni AI strežnik (Ollama + {gpu} GPU) se zaganja...",
      rmOllamaCpu: "Lokalni AI strežnik (Ollama CPU/RAM) se zaganja...",
      rmNoPubKey: "Brskalnik ne podpira izvoza javnega ključa (getPublicKey).",
      rmNoPasskeyKey: "Javni ključ Passkeyja ni na voljo.",
      rmAccessMode: "Način dostopa",
      rmPullStart: "Zaganjam prenos...",
      rmLoadVram: "Nalagam v VRAM...",
      rmShutting: "Ugašam...",
      rmPullBegin: "Začenjam prenos modela v ozadju...",
      rmLoadModel: "Nalagam model v VRAM...",
      rmFreeVram: "Sproščam VRAM...",
      rmPullBg: "Prenos modela poteka v ozadju, lahko mirno brskaš po drugih zavihkih!",
      rmLoaded: "Model uspešno naložen v VRAM",
      rmUnloaded: "Model ugasnjen, VRAM sproščen",
      rmEnabling: "Omogočam...",
      rmSetupError: "Napaka nastavitve: {err}",
      rmStopping: "Ustavljam...",
      rmDeleting: "Brišem...",
      rmCustomModel: "Vnesi poljuben model...",
      rmProviders: "Claude Code, Codex, Antigravity ali lokalni Ollama model.",
      rmAgentSessions: "Seje agenta",
      rmSessions: "Seje",
      rmLastFailed: "Zadnja naloga ni uspela",
      rmProcessing: "Obdeluje nalogo",
      rmStopZero: "Ustavi (0 RAM/VRAM)",
      rmSecureLogin: "Zaganjam varno prijavno sejo v izoliranem profilu...",
      rmAddProfileFirst: "Pred ustvarjanjem agenta dodaj vsaj en profil (Claude Code, Codex, Antigravity ali lokalni Ollama model).",
      rmSignInTitle: "Prijava v nadzorno ploščo",
      rmFirstRun: "Prvi zagon · ustvari organizacijo",
      lxLocalOllama: "Lokalni / Ollama",
      lxSignInAgain: "Prijavi se znova",
      lxNeedsLogin: "Profil {name} potrebuje prijavo",
      lxAgentsBlocked: "Njegovi agenti do prijave ne morejo delati.",
      lxEffLow: "Nizka (low)",
      lxEffMed: "Srednja (medium)",
      lxEffHigh: "Visoka (high)",
      lxEffMax: "Maksimalna (max)",
      lxCheckGpu: "Preverjam GPU...",
      lxSetupGpu: "Nastavljam GPU...",
      lxAutoGpu: "Samodejno nastavi z GPU",
      lxPassthrough: "GPU passthrough aktiven",
      lxActiveVram: "Aktivno v VRAM: {gb} GB",
      lxZeroVram: "0 GB v VRAM",
      lxUseGpu: "Uporabi GPU (VRAM + RAM razbremenitev)",
      lxManage: "Upravljaj",
      lxEndpointOpt: "openai_endpoint (Lokalni Ollama / Qwen3 / vLLM)",
      lxCliProfile: "CLI Profil",
      lxAgentDashboard: "Dashboard agenta",
      lxNamePasskey: "Poimenuj svoj Passkey (npr. MacBook Touch ID, iPhone Face ID):",
      lxMyPasskey: "Moj Passkey",
      lyBack: "‹ Nazaj na pregled",
      lyAgentList: "Seznam agentov",
      lyRecentChats: "Zadnji pogovori",
      lyAutoCollab: "Samodejno sodelovanje",
      lyLocalModels: "Lokalni modeli",
      lyAutoLoad: "Samodejno nalaganje na zahtevo in izklop po 5 minutah neaktivnosti.",
      lyPullHint: "Prenesi poljuben Ollama model (npr. qwen3:8b, llama3.2:3b, hf.co/...)",
      lyAgentsWithAccess: "Agenti z dostopom",
      lyDeptsWithAccess: "Oddelki z dostopom",
      lyAssignedAgents: "Dodeljeni agenti",
      lyAssignedDepts: "Dodeljeni oddelki",
      lyCheckingLogin: "Preverjam prijavo...",
      lySavingProfile: "Shranjujem profil...",
      lyCreatingDesk: "Ustvarjam namizje...",
      lyCreatingAgent: "Ustvarjam agenta...",
      lzCopy: "Kopiraj",
      lzModelHint: "npr. claude-opus-4-6, gpt-5.3-codex, qwen3:8b",
      lzProfile: "Profil",
      lzAgents: "Agenti",
      lzModels: "Modeli",
      lzDesktops: "Namizja",
      lzWorking: "Dela",
      lzNeedsAttention: "Potrebuje pozornost",
      lzMailbox: "Nabiralnik",
      lzMailboxOn: "{mailbox} na {host}",
      lzChecking: "Preverjam...",
      lzProfileReady: "{name} je pripravljen!",
      lzSaving: "Shranjujem..."
    },
    en: {
      navWork: "Work",
      navCollab: "Collaboration",
      navSystem: "System",
      chat: "Chat & Sessions",
      world: "World & Agents",
      overview: "Overview",
      usage: "Usage & TPM",
      tasks: "Tasks",
      profiles: "Profiles & Models",
      rooms: "Rooms & Org",
      integrations: "Integrations",
      security: "Security",
      more: "More",
      login: "Sign in",
      connected: "Connected",
      liveBadge: "Connected to Botbook API",
      greeting: "Good day",
      overviewSub: "Full control: TPM, tok/s, budgets, agents, sessions, and tasks.",
      kpiTpm: "Tokens / min (TPM)",
      kpiTps: "Generation speed",
      tpmHistory: "Token throughput (TPM · last 12 min)",
      modelThroughput: "Throughput by model",
      attention: "Needs attention",
      recentActivity: "Recent sessions & activity",
      chatTitle: "Main chat",
      chatPlaceholder: "Write a message or task for the agent...",
      send: "Send",
      worldTitle: "World & agents",
      newAgent: "New agent",
      confirmDesktopDelete: "Delete this desktop?",
      confirmNodeRevoke: "Revoke this machine?",
      confirmTokenRevoke: "Revoke this token? The browser or device which uses it, this one included, is signed out.",
      confirmPasskeyDelete: "Remove this passkey? It can no longer be used to sign in.",
      confirmVaultDelete: "Remove this vault?",
      confirmCatalogDelete: "Remove this catalog item?",
      confirmLettaDelete: "Remove this Letta server and its links?",
      confirmPluginDelete: "Remove this plugin and its links?",
      sandboxActive: "Sandbox available",
      sandboxUnavailable: "Sandbox unavailable",
      sandboxUnknown: "Sandbox state unknown",
      sandboxOnNote: "CLI profiles (Claude Code, Codex) run in a separate sandbox with separate data for each profile.",
      sandboxOffNote: "The server does not confirm a sandbox, so isolation of CLI profiles is not guaranteed.",
      loadFailed: "Some data could not be refreshed. Showing what was loaded last.",
      loadIncomplete: "The data has not loaded yet. Try again in a moment.",
      claudeConsent: "I consent to agents on this profile using my Claude subscription.",
      claudeConsentLater: "Profile saved without consent. To sign in, enable the Claude subscription on the profile card.",
      cliNoApiKeys: "API keys are billed separately, so this sign-in does not accept them. For paid API use add an openai_endpoint profile.",
      cliTokenHelp: "Paste the OAuth token from claude setup-token (sk-ant-oat01-…). It is stored only in this profile's own folder.",
      cliTokenLabel: "Claude OAuth token (sk-ant-oat01-…)", cliTokenSave: "Save and connect Claude",
      cliCodeStep: "Step 2: paste the code shown on the sign-in page", cliCodePlaceholder: "Paste the confirmation code here...",
      cliDeviceStep: "Step 2: enter the device code on the sign-in page. Botbook notices by itself when the sign-in succeeds.",
      desktopSignIn: "Sign-in for the direct link", desktopUser: "User", desktopPassword: "Password", desktopCopyPassword: "Copy password",
      desktopNoPassword: "This desktop has no password: anyone who can reach its direct port can use it.",
      desktopSetPassword: "Set a password (restarts)", desktopRecreate: "Only a newly created desktop gets a password.",
      desktopAdminOnly: "Only an administrator can open and manage a desktop.",
      loginStarting: "Starting the sign-in environment", loginReady: "The link is ready, waiting for your sign-in", loginChecking: "Checking the sign-in with the provider", loginSlow: "taking longer than usual", copyLink: "Copy link", copied: "Copied to the clipboard", copyFailed: "Copying failed", worldResetLayout: "Reset arrangement", worldDragHint: "Drag cards anywhere. The arrangement is saved in this browser.", backupTitle: "Backup models", backupHelp: "A backup takes over only when the profile before it cannot be reached: signed out, server not answering, or quota used up. For each backup you choose the profile and the model.", backupPrimary: "Primary", backupNone: "No backup: if the primary profile fails, the task fails.", backupUp: "Move up", backupUpShort: "Up", backupDownShort: "Down", backupDown: "Move down", backupRemove: "Remove", backupPaid: "Allow backups with a paid API key", backupSaved: "Backup models saved", backupNeedsProfile: "A backup needs another AI profile.", agentWorking: "is working…", localSpeed: "Local model speed", speedLast: "Last answer", speedAvg: "Average", lastDuration: "Last duration", tokensInOut: "Tokens in / out", runsCount: "Runs", noRuns: "No measured runs yet.", speedNote: "Speed is output tokens per second of the whole run, including model loading.", vaultSection: "Obsidian vaults", vaultAdd: "Add an Obsidian vault", vaultNone: "none added yet", vaultRead: "read only", vaultWrite: "read and write", vaultWho: "Who has access", vaultNobody: "Nobody has access yet.", vaultEdit: "Edit access", vaultOpen: "Open vaults and skills", vaultLine: "Vault access", vaultWithAccess: "with access", lettaSection: "Letta memory", lettaIntro: "Letta is an agent memory server. Link a server to agents or to every agent of a department. Memory calls from agents are not built yet: for now only who would have access is stored.", lettaNone: "No Letta server added yet.", lettaAdd: "Add a Letta server", lettaName: "Server name", lettaUrl: "Address (https://…, http only on a local network)", lettaKeyNew: "API key (optional)", lettaKeyReplace: "New API key (empty: keep the current one)", lettaKeySet: "key stored", lettaKeyNone: "no key", lettaKeyClear: "Delete the stored key", lettaCreate: "Add server", lettaEdit: "Edit server", lettaLinks: "Access", lettaRemove: "Remove", lettaAdded: "Letta server added", lettaSaved: "Letta server saved", lettaRemoved: "Letta server removed", lettaLinksSaved: "Letta access saved", pluginSection: "Claude Code and Codex plugins", pluginIntro: "A plugin is only a record: a name, a provider and a reference (a marketplace ID or a git address). The server does not download or run it, and installing it in the provider's command line tool is not automated. Link a plugin to agents or to every agent of a department; an agent gets the plugins of its own links and of its departments that are switched on and match the provider of its profile.", pluginNone: "No plugin added yet.", pluginAdd: "Add a plugin", pluginName: "Name", pluginProvider: "Provider", pluginSource: "Reference (e.g. name@marketplace, owner/name or https://github.com/owner/repo.git)", pluginNote: "Note (optional)", pluginCreate: "Add", pluginEdit: "Edit", pluginRemove: "Remove", pluginLinks: "Links", pluginAgents: "Agents", pluginDepartments: "Departments", pluginOn: "on", pluginOff: "off", pluginTurnOn: "Switch on", pluginTurnOff: "Switch off", pluginEnabled: "Switched on", pluginNobody: "Not linked to anyone.", pluginReach: "agents get it", pluginAdded: "Plugin added", pluginSaved: "Plugin saved", pluginRemoved: "Plugin removed", pluginLinksSaved: "Plugin links saved", lettaAgents: "Agents", lettaDepartments: "Departments", lettaRead: "read", lettaWrite: "read and write", lettaNoAccess: "no access", lettaNobody: "Nobody has access yet.", lettaReach: "agents with access (including through departments)", lettaStrongest: "An agent and its department both linked: the stronger access applies.", autoBackupNote: "A backup is made automatically every week and the last 8 are kept. Manual backups stay.", autoBackupNext: "Next automatic one", autoBackupTag: "automatic", manualBackupTag: "manual", accessTitle: "Accounts and limits", accessEdit: "Edit limits", accessHelp: "Nothing is limited until you set it. At a limit the next backup account takes the task; without one it waits.", accessAllowed: "May use this account", accessWeekly: "Tokens per week", accessPercent: "Account limit in %", accessNoLimit: "no limit", accessPercentNote: "The provider reports the percent for the whole account; Botbook reads it every 10 minutes.", accessNoPercent: "This account reports no percent.", accessSaved: "Limits saved", accessNone: "This agent has no limits.", accessOverview: "Limits per agent and account", accessOverviewHelp: "Use over the last 7 days against the configured limits. Only provider-reported tokens count.", accessEmpty: "No limits are set. Set them in the world view: pick an agent and Edit limits.", accessOpen: "in use", accessNotAllowed: "not allowed", accessTokenLimit: "token limit reached", accessAccountPercent: "account above its limit", accessPercentUnknown: "percent unknown, account paused", accessTokens: "tokens", accessAccount: "Account",  userRights: "Rights", userAllProfiles: "May use every AI profile", userSomeProfiles: "Allowed AI profiles", userPercent: "Highest share of an account in % (then waits)", userPercentNote: "Applies to profiles which report a percent. Without a fresh reading the person waits.", userProfileCount: "Profiles", userAllAgents: "May use every agent", userSomeAgents: "Allowed agents", userWeekly: "Tokens per week for their tasks", userSaved: "Rights saved", userUnrestricted: "The owner and administrators are never limited.", userAll: "every agent", userCount: "Agents allowed", errorAccess: "The rules do not allow this task (agent or account not allowed).", newTaskMode: "New task", continueMode: "Continue conversation", newTaskHint: "The next message starts a new session without earlier context.", continueHint: "The agent also receives this session's conversation.", sessionPick: "Session", historyDownload: "Download history (.md)", historyFailed: "The history could not be downloaded.", liveThinking: "Thinking", liveSteps: "Work so far", liveAnswer: "Answer in progress", showProcess: "Show the work and thinking", liveChars: "characters", designScreen: "Screen", screen_scene: "Scene", screen_desktop: "Desktop", screen_laptop: "Laptop", screen_tabletWide: "Tablet landscape", screen_tablet: "Tablet", screen_phone: "Phone", screen_phoneSmall: "Small phone", designEditHint: "Drag an element with the mouse, or pick it and move it with the arrow keys (Shift for a bigger step). On the Scene screen a change applies everywhere, otherwise only to that kind of device. Changes are kept in this browser.", designLayer: "Selected element", designSmaller: "Smaller", designBigger: "Bigger", designReset: "Reset element", designCheck: "Check again", designSend: "Prepare a fix for the agent", checkRunning: "Checking every screen…", checkClean: "The check found no problems.", checkFound: "Problems found", issue_off: "reaches past the edge of the screen", issue_jump: "jumps (the motion is not smooth)", issue_small: "text is smaller than 11 px", issue_covered: "text is covered by", issue_seam: "jump when the animation repeats", issueFps: "Frame rate too low in this browser", packetAsk: "Review and fix these problems in the scene. Keep the manual offsets (place) unless they cause a problem.", packetNone: "the automatic check found no problems", allScreens: "All screens", designMode: "Design", designHint: "The agent describes an animated scene in a short format and Botbook draws it. Show it from the chat, pause it, scrub through time and download it as HTML.", designShow: "Show", designPlay: "Play from the start", designTime: "Time in the scene", designSave: "Download HTML", designLayers: "layers", designInvalid: "The scene cannot be shown:", buildMode: "Build setup", buildHint: "The agent prepares a plan (agents, departments, models, skills, vaults). Nothing changes until you click Apply.", buildChip: "Setup builder", planTitle: "Planned changes", planApply: "Apply plan", planApplied: "The plan is applied", planAdminOnly: "Only an administrator can apply a plan.", planInvalid: "The plan cannot be used:", planEmpty: "The plan changes nothing.", planDeletes: "Permanent removals", planTypeWord: "For more than three removals type", planWord: "DELETE", planConfirm: "Confirm and apply", planRunning: "Applying…", planDone: "done", planFailed: "failed", planNewAgent: "New agent", planNewDept: "New department", planNewSkill: "New skill", planNewVault: "New vault", planRemoveAgent: "Remove agent", planRemoveDept: "Remove department", planBackups: "backups", planFirst: "first message (sent at once)", planRole: "agent instructions", planContent: "skill content", planRaw: "Raw plan", fullMessage: "Full message", removeAgent: "Remove agent", removeAgentHelp: "The agent can no longer work and leaves the lists; past tasks stay. Type its name to confirm.", removeAgentDone: "Agent removed", codeNav: "Code", codeTitle: "Code in a desktop", codeSub: "Assemble a team for a git project. Botbook prepares a script you run in the virtual desktop's terminal; you sign in to Claude Code there.", codeName: "Project name", codeRepo: "Git repository", codeRepoHint: "https://… or git@… without a password in the address", codePrompt: "What the team should do", codeLead: "Main agent (coordinator)", codeLeadHint: "It first judges your plan and team, proposes better ones and waits for your approval.", codeProfile: "Profile", codeProfileDefault: "Desktop default sign-in", codeProfileHint: "Each profile keeps its own Claude Code sign-in in the desktop, so you sign in once per profile on its first run.", codeModel: "Model", codeEffort: "Effort", codeTeam: "Agent builder", codeCount: "Count", codeRole: "Role (optional)", codeAdd: "Add agents", codeRemove: "Remove", codeNoTeam: "The team is empty: the main agent works alone.", codeCustom: "Another model…", codeMake: "Prepare script", codeScript: "Script for the desktop terminal", codeSteps: "Open the desktop, open a terminal in it, paste the script and press Enter. On the first run sign in to Claude Code yourself.", codeCopy: "Copy script", codeDownload: "Download .sh", codeOpenDesk: "Open desktop", codeNoDesk: "No desktop is running. Create or start one on the Desktops page.", codeBadName: "Enter a project name.", codeBadRepo: "The repository address is not valid (https://… or git@…, no password in it).", codeBadPrompt: "Describe what the team should do.", codeBadModel: "The model name contains characters which are not allowed.", codeTooMany: "At most 20 agents.", codeOwnBranches: "Each agent on its own branch in its own folder", codeOwnBranchesHint: "Folder work/name in the project and branch botbook/project/name. The main agent reviews and merges their work.", codeAutoPush: "Commit and push to GitHub regularly", codeAutoPushHint: "Only to botbook/… branches, at least every 5 minutes of work and at the end. If GitHub does not work, Claude stops. The desktop must be signed in for pushing. .env files and keys are not committed automatically.", codeProjects: "Projects", codeMine: "Mine", codeAll: "All", codeSearch: "Search projects", codeOthers: "someone else's", codeNoMatch: "No projects.", codeOpen: "Open", codeResume: "Continue last session", codePick: "Choose a session", codeForget: "Remove from the list", codeNewProject: "New project", codeContinueSteps: "Paste into the desktop terminal. Claude Code opens in this project with the team as it is saved now.",  backupModel: "Backup model", backupAdd: "Add backup", backupProfile: "Backup profile", backupOptional: "Backup model (optional)", backupNoneChoice: "No backup", desktopExpose: "Enable through the domain", desktopExposeHelp: "To open it through the domain (HTTPS) the desktop restarts once. The open session ends, data stays.", desktopExposed: "The desktop is restarting", desktopOpenFailed: "The desktop could not be opened.", freshStart: "Fresh start", freshStartHelp: "Permanently deletes every agent, AI profile (local ones and Claude/Codex sign-ins too), department, room, chat, task, schedule and connection (Telegram, mail, webhooks). Users and sign-in, desktops, vaults, skills, downloaded models and backups stay. One new agent, lead, remains on the test profile.", freshStartBackup: "A database backup is made first. Provider sign-ins are not part of it, so you will have to sign in again.", freshStartType: "Type the organization name to confirm", freshStartDo: "Delete and start over", freshStartDone: "The fresh start is done. Backup", freshStartFolders: "Profile folders which could not be deleted", freshStartBusy: "A task is still running. Wait for it to finish and try again.", freshStartName: "The organization name does not match.", trashTitle: "Bin", trashHelp: "Removed agents wait here. A restored agent gets its history and profile back; department membership, user access and account limits are set again by hand.", trashEmpty: "The bin is empty.", trashRestore: "Restore", trashRestored: "Agent restored", trashGroup: "Remove a group of agents", trashGroupHelp: "Tick the agents which go to the bin. Queued tasks fail and the agent lead stays. You can restore them from the bin.", trashGroupNone: "No agents to remove.", trashGroupWord: "Type DELETE to confirm", trashGroupDo: "Move to the bin", trashGroupDone: "Moved to the bin", trashGroupFailed: "failed", trashFreshNote: "A fresh start does not use the bin: it only makes a database backup first.", desktopRepair: "Restore connection", desktopRepairing: "Restoring...", desktopRepaired: "The connection is restored", desktopNoAddress: "The desktop is running but has no network address.", desktopNoCapacity: "The server has no free CPU or memory for this desktop. Stop or delete another desktop, or choose fewer cores.",
      waitingQuestion: "Awaiting human answer",
      waitingBus: "Waiting for another agent",
      roomQuestionsTitle: "Room questions",
      questionYes: "Yes",
      questionNo: "No",
      questionOpen: "Awaiting answer",
      authorMail: "Email", authorWebhook: "Webhook (outside content)", authorBridge: "Another organisation (outside content)",
      authorSelf: "User",
      authorOther: "Another user",
      authorUnknown: "Unknown source",
      questionAnswered: "Answered",
      questionExpired: "Expired",
      questionReadOnly: "Write access to this room is required to answer.",
      questionAnswerSaved: "Answer saved",
      questionLoadFailed: "Questions could not be loaded.",
      questionRetry: "Retry",
      questionOlder: "Older questions",
      questionLatest: "Latest questions",
      agentSettingsIncomplete: "The agent was created, but some settings could not be saved. Complete them in the agent editor.",
      profilesTitle: "Profiles & local models",
      profilesSub: "Supports local models (Qwen3-Coder-30B-A3B-Instruct Q5_K_M, Qwen3.6-35B-A3B) and CLI drivers (Antigravity, Codex, Claude).",
      newProfile: "New profile",
      quickPresets: "Recommended local models (1-tap setup)",
      usePreset: "Configure profile",
      usageTitle: "Limits and usage",
      usageSub: "Subscription limits in percent, plus recorded tokens and speed.",
      usageNotice: "Recorded attempt ledger. When no rate schedule is configured, cost stays unknown (never fake 0 €).",
      tasksTitle: "Tasks",
      tasksSub: "Task queue, task creation, and approvals.",
      newTask: "New task",
      approve: "Approve",
      reject: "Reject",
      roomsTitle: "Rooms & organization",
      roomsSub: "Organization charter, node identity, departments, and collaboration rooms.",
      integrationsTitle: "Integrations, bridges & desktops",
      integrationsSub: "All optional modules are off by default and administrator-controlled.",
      securityTitle: "Security, tokens & preferences",
      securitySub: "The sign-in stays in this browser until you sign out or the token expires. On a trusted device a passkey is enough; passkeys (WebAuthn) and TOTP 2FA are supported.",
      username: "Username",
      password: "Password",
      mfaCode: "MFA code (optional)",
      mfaToggle: "I have a 2FA code (authenticator or recovery)",
      signInFailed: "Sign in failed",
      signedIn: "Signed in",
      secondFactorNeeded: "The password is right, but this account needs a second step: press \"Sign in with passkey\" (keep the password filled in), or enter an authenticator or recovery code and sign in again.",
      passkeySignIn: "Sign in with passkey",
      passkeyNeedUser: "Enter your username.",
      passkeyFirstTime: "Sign in with password and passkey on this device first. Enter the password and press again.",
      passkeyHttps: "Passkeys need HTTPS (or localhost).",
      passkeySignedIn: "Signed in with passkey.",
      passkeyTrusted: "Signed in with passkey. This device is now trusted.",
      passkeyDeviceGone: "This device is no longer trusted. Enter the password too and try again.",
      passkeyFailed: "Passkey sign-in failed",
      passkeyReauth: "Confirm your password (and a code if TOTP is on) before adding a passkey. Turn TOTP on too and keep its recovery codes, so that a lost passkey cannot lock you out.",
      passkeyPassword: "Your password",
      passkeyCode: "Authenticator or recovery code (if on)",
      passkeyNeedPassword: "Enter your password to add a passkey.",
      passkeyNeedCode: "Also enter an authenticator or recovery code.",
      profileHalfSaved: "Profile created, but its endpoint was not saved",
      deptHalfSaved: "Department created, but the desktop was not linked",
      otherUser: "another user",
      epKey: "API key",
      epKeyAgain: "The saved key cannot be kept: enter it again.",
      bridgeOrg: "Organization",
      recoveryTitle: "Recovery codes",
      recoveryHint: "Shown only once. Save them before closing this window; each works once.",
      recoveryCopy: "Copy codes",
      recoveryDownload: "Download file",
      recoverySaved: "I saved the codes",
      totpEnabled: "TOTP 2FA is on. Save the recovery codes.",
      passkeyDenied: "Wrong password or code.",
      connectApi: "Sign in to server",
      logout: "Sign out",
      unknown: "unknown",
      inputLbl: "Input",
      cachedLbl: "Cached",
      outputLbl: "Output",
      stateLbl: "State",
      driverLbl: "Model / Driver",
      speedLbl: "Speed",
      costLbl: "Cost",
      close: "Close",
      save: "Save",
      profileName: "Profile name",
      driverKind: "Driver",
      endpointOrigin: "Local origin (loopback)",
      modelName: "Model ID",
      animOn: "Animations enabled",
      animOff: "Animations disabled",
      noTasks: "No tasks in this filter.",
      all: "All",
      running: "Running",
      awaiting: "Awaiting approval",
      done: "Done",
      chatAnswered: "The agent answered",
      chatTaskFailed: "The task failed",
      chatSentToAgent: "Sent to the agent",
      chatMarkAnswered: "Answered",
      chatMarkFailed: "Failed",
      chatMarkSent: "Sent",
      chatThinking: "Model reasoning",
      chatQueued: "Waiting in the queue...",
      chatThinkingAnswer: "Thinking and preparing an answer...",
      chatNeedsApproval: "<b>The task waits for your approval</b> before it runs.",
      chatApproveNow: "Approve now",
      chatErrInterrupted: "The task was interrupted twice by a server restart, so it is not run again. Send the message again.",
      chatErrDriver: "The AI provider or local Ollama server was unreachable or the model is not ready. Check the profile under Models & Profiles.",
      chatErrQuota: "The provider limit or quota was reached.",
      chatErrSandbox: "The isolated sandbox for this provider is not available.",
      chatAgentFailed: "The agent could not answer ({code})",
      chatOpenProfiles: "Open Models & Profiles",
      chatOpenTasks: "View tasks",
      chatWhoThinking: "{who} is thinking and preparing an answer...",
      chatPickAgent: "Choose the active agent for the chat",
      chatDirectHint: "Direct chat · pick an agent above",
      chatCreateFirstHint: "Create the first agent to start a chat.",
      chatEditAgentTitle: "Edit this agent's description, model and skills",
      chatNewAgent: "New agent",
      chatNoAgentTitle: "You have not created an agent yet",
      chatNoAgentText: "Create an agent, pick a Claude, Codex or local Ollama model for it and write its role.",
      chatCreateFirst: "Create the first agent",
      chatOpenModels: "Open Models",
      chatWithAgent: "Chat with agent {name}",
      chatActiveModel: "Active model: {model}. Write the first message below.",
      chatEnterHint: "Enter to send · Shift+Enter for a new line",
      chatNoAgents: "No agents. Click <b>+ New</b> above.",
      chatNoSessions: "No sessions. Click <b>+ New</b> above.",
      chatNew: "New",
      chatNewSession: "New",
      edit: "Edit",
      chatEmptySession: "The session is empty. Write a message below.",
      chatEffortTitle: "Reasoning level (effort)",
      roomsCharter: "Organization charter",
      roomsPurpose: "Purpose",
      roomsPurposeHint: "What is the main goal of your team or organization?",
      roomsInstr: "Shared instructions for all agents",
      roomsInstrHint: "General rules, communication style, limits...",
      roomsSaveCharter: "Save charter",
      roomsCollab: "Collaboration rooms",
      roomsNew: "New room",
      roomsNoMessages: "No messages in this room.",
      roomsMsgPlaceholder: "Message to the room...",
      roomsNone: "No rooms yet. Click \"+ New room\".",
      roomsDefaultName: "Room {n}",
      roomsCreated: "Room created",
      worldNoRoomChats: "No conversations in the rooms yet.",
      worldNothingWaits: "Nothing is waiting for you.",
      worldRepeat: "Repeats",
      worldMaxPerHour: "At most per hour",
      worldNextRun: "Next run",
      worldSchedOff: "Turn the schedule off",
      worldSchedOn: "Turn the schedule on",
      worldSchedOnToast: "Schedule turned on",
      worldSchedOffToast: "Schedule turned off",
      worldRoom: "Room",
      worldTrigger: "Trigger",
      worldTriggerIdle: "Until you add a rule, this trigger does nothing. All are off by default.",
      worldOpenIntegrations: "Open integrations",
      worldNoMembers: "No members",
      worldMsgAsYou: "Message to the room (as you)",
      worldMsgNote: "Agents read the message on their next task; they do not answer by themselves.",
      worldOnCap: "On",
      worldOffCap: "Off",
      worldUnknown: "Unknown",
      worldLoopText: "Agents can answer each other in rooms by themselves, within strict limits. Off by default.",
      worldPolCheck: "Check interval",
      worldPolBudget: "Minimum remaining budget",
      worldPolTurns: "Maximum turns",
      worldPolCooldown: "Pause between replies",
      ovModels: "Models", ovDesktops: "Desktops", ovSteps: "steps", ovReady: "ready", ovActive: "active", ovTotal: "total · 1-click remote", ovCores: "cores", ovMockModel: "test (mock)", ovVaults: "Vaults & skills", ovProfileHint: "e.g. Claude Pro, Codex, local Qwen3",
      errReason: "Reason: {reason}", everyDays: "every {n} days", everyHours: "every {n} h", everyMinutes: "every {n} min", everySeconds: "every {n} s", lastTaskFailed: "The last task of agent {agent} failed",
      worldPolTasks: "Most tasks per hour",
      worldPolQuota: "Unknown subscription quota",
      worldAllowed: "allowed",
      worldNotAllowed: "not allowed",
      worldPolicyAdmin: "Only an administrator can see the policy.",
      worldOrgRoom: "Organization room",
      worldLoopChip: "Loop: {state}",
      bgDeskStarting: "Desktop {name} is starting…",
      webAccess: "Internet access",
      webAccessHint: "The agent can search the web and read pages. Pages can contain misleading instructions.",
      webFetch: "Read whole pages",
      webFetchHint: "The agent can open a page and read all of it.",
      webFetchVaultHint: "This agent has a vault. A misleading page could persuade it to send that data out.",
      toWebFetchOn: "Reading whole pages is on",
      toWebFetchOff: "Reading whole pages is off",
      toWebOn: "Internet access is on",
      toWebOff: "Internet access is off",
      ixTpmChart: "TPM chart",
      ixPeak: "Peak",
      ixNearLimit: "Profile {name} is close to its limit",
      ixSelection: "Selection details",
      ixLinkedProfiles: "Connected AI profiles",
      ixNewVm: "New virtual desktop",
      ixDeptCount: "{n} departments",
      ixDeptManage: "{n} departments · click to manage",
      ixOrgCounts: "{a} agents · {d} departments",
      ixLibrary: "Universal skills and plugins",
      ixPasskey2fa: "Passkey for 2FA",
      ixVaultAccess: "Vault access",
      ixAssign: "Assign",
      ixEditEndpoint: "Edit endpoint",
      ixSignInTo: "Sign in to {name}",
      ixSignInFailed: "Sign-in failed",
      ixVmStarting: "The desktop is starting in the background",
      ixVmStopped: "Desktop stopped",
      ixVmDeleted: "Desktop deleted",
      ixPassMismatch: "The passwords do not match.",
      ixWorldSub: "Organizations, their agents and the conversations between them. Click anything for details.",
      ixDept: "Department",
      ixGroupRoom: "Group room",
      ixFit: "Fit",
      ixReactCode: "React code",
      planAgentsWord: "Agents",
      worldLoopOn: "on",
      worldLoopOff: "off",
      worldEntryPoints: "Entry points",
      worldLinkOrgs: "Link organizations",
      worldZoomOut: "Zoom out",
      worldZoomIn: "Zoom in",
      worldKeyRoom: "Room (agent conversation)",
      worldKeyBridge: "Bridge between organizations",
      worldKeyTrigger: "Enabled trigger",
      worldMailImap: "Email (IMAP)",
      worldWhatsUp: "What is going on",
      worldPickHint: "Pick an agent, room, organization or trigger. Below is what waits for you.",
      autoSchedules: "Schedules",
      autoWebhooks: "Webhooks",
      autoSchedulesWhat: "At the set interval a schedule creates a task for the chosen agent by itself. The answer is written to the chosen room.",
      autoWebhooksWhat: "An outside service sends a signed request; Botbook checks the signature, writes the content to the room and creates a task for the agent.",
      autoMailWhat: "Botbook reads the chosen mailbox. A new message arrives in the room as untrusted content and creates a task for the agent.",
      autoTelegramWhat: "Allowed users write to the bot; the message goes to the chosen agent session and the answer returns to the chat.",
      wiModel: "Active model",
      wiState: "Status",
      wiSpeed: "Speed",
      wiAgentDesc: "Agent description / role",
      wiDescHint: "e.g. DevOps engineer for TrueNAS, answer in English...",
      wiProfile: "Profile / provider",
      wiProviderModel: "Provider model",
      wiSaveAgent: "Save agent settings",
      proactTitle: "Proactivity",
      proactLevel: "Level",
      proact_off: "Off", proact_low: "Low", proact_medium: "Medium", proact_high: "High",
      proactHint_off: "The agent answers only when somebody writes to it.",
      proactHint_low: "Speaks up only when something matters.",
      proactHint_medium: "Regularly looks for the next useful step and reports briefly.",
      proactHint_high: "Always has something in progress and reports often. Uses the most quota.",
      proactRoomHint: "Results appear in the shared organization room.",
      proactNeedsDesc: "This agent has no description. It goes by the description, so add one above.",
      proactInterval: "How often it checks",
      proactText: "Instructions for working on its own",
      proactRestore: "Restore default text",
      proactConsent: "This agent may work by itself in the background and use up the quota of the connected profile.",
      proactSave: "Save proactivity",
      proactStateOff: "Off.",
      proactStateOn: "On. Next check: {when}",
      proactStateStopped: "Not running. Choose a level and save to turn it on.",
      proactNeedConsent: "Confirm that the agent may work in the background.",
      proactTooLong: "The instructions are too long: {bytes} of at most 8192 bytes.",
      proactSaved: "Proactivity saved.",
      proactAlreadyOff: "Proactivity is already off.",
      proactRebound: "Settings saved. Proactivity has to be confirmed again for the new profile.",
      proactScheduleTag: "Proactivity",
      proactDefault_low: "Speak up only when you notice something important: a problem, an approaching deadline or a clear improvement in your field. Then say in a few sentences what you noticed and what you propose.",
      proactDefault_medium: "Regularly look for the next useful step in your job. Prepare a draft or check something, then report briefly what you found and what you propose.",
      proactDefault_high: "Act like a very engaged colleague who always has something in progress. Each time, pick the most useful thing in your field and take it as far as you can in your workspace. Say what is done and what you take on next. If you need a decision, ask one concrete question.",
      wiAgentVaults: "Agent Obsidian vaults",
      wiSkillsPlugins: "Universal skills & plugins",
      wiSaveVaults: "Save agent vaults & skills",
      wiSandboxDesk: "Sandbox desktop",
      wiInherit: "Inherit from department / none",
      wiDept: "Department",
      wiRevision: "Revision",
      wiDeptDesk: "Department sandbox desktop",
      wiNoDesk: "No desktop",
      wiDeptAgents: "Agents in the department",
      wiSaveMembers: "Save department members",
      wiMachine: "Machine / remote desktop",
      wiMachineName: "Machine",
      wiRevokeMachine: "Revoke machine",
      wiSharedInstr: "Shared instructions",
      wiNotSet2: "None set.",
      wiNotSet1: "Not set.",
      wiInstrNote: "Agents receive them as data. They do not change server rules.",
      wiServer: "Server",
      wiPrimary: "primary",
      wiDepts: "Departments",
      wiRooms: "Rooms",
      wiEditCharter: "Edit charter and rooms",
      wiGpu: "Local GPU / VRAM",
      wiQwen: "Qwen3 local models",
      wiInVram: "in VRAM",
      wiSleeping: "sleeping",
      wiNotInstalled: "not installed",
      wiInstall: "Install",
      wiStart: "Start",
      wiStop: "Stop",
      wiOpenProfiles: "Open Profiles & Models",
      wiIsolation: "Isolation",
      wiSandboxIso: "Sandbox isolation",
      wiKernel: "Kernel / mode",
      wiInfra: "Infrastructure",
      wiPrimaryServer: "Primary server",
      wiRemoteDesktops: "Remote desktops",
      wiTasks: "Tasks",
      wiRemoteNodes: "Remote nodes",
      wiOpenIntegrations: "Open Integrations & Desktops",
      wiOfEnabled: "{active} of {total} enabled",
      wiNotConfigured: "not configured",
      wiOrgN: "Organization {id}",
      wiBridgeState: "Bridge {state}",
      wiActive: "active",
      worldOffWord: "off",
      wiTriggers: "What can trigger it",
      wiOnlyYou: "Only your messages and tasks.",
      wiEnabledWord: "enabled",
      wiDisabledWord: "disabled",
      wiInRoom: " · room {name}",
      wiRoomEmpty: "No messages in this room yet.",
      unknownAgent: "Unknown agent",
      pfNoSensor: "No sensor",
      pfGpuOn: "GPU active",
      pfCpuMode: "CPU mode",
      pfServerStopped: "Server stopped",
      pfNoLimits: "No limits detected",
      pfSessGpu: "Session started with the GPU",
      pfSessCpu: "Session in CPU mode",
      pfSessStopped: "AI server stopped",
      pfGpuDetected: "Graphics card detected in the environment",
      pfRamUse: "{pct}% used",
      pfNoData: "No data",
      pfTemp: "Temperature",
      pfTempHigh: "High temp.",
      pfTempNormal: "Normal",
      pfSensorHidden: "Host sensor hidden",
      pfGbInVram: "{gb} GB in VRAM",
      pfNoGpu: "No GPU",
      pfLimits: "Limits",
      pfWarning: "Warning",
      pfNoLimitsMark: "No limits",
      pfStarting: "Starting...",
      pfApplyRestart: "Apply settings (restart)",
      pfStartOllama: "Start Ollama manually",
      pfServerActive: "Local AI server active · auto-off {idle}",
      pfLocalStopped: "Local AI server stopped",
      pfRuntimeOff: "Local runtime off",
      pfModelsNote: "Models are stored in <code>/data/models/ollama</code>. If the GPU does not have enough VRAM for a whole model, Ollama splits the layers between the GPU and system RAM by itself and unloads the model after 5 minutes of inactivity.",
      pfReady: "Running and ready (100%)",
      pfIgniting: "Starting up...",
      pfStopped: "Stopped",
      pfOllamaState: "<b>Ollama server status:</b>",
      pfOllamaStateLbl: "Ollama server status:",
      pfOllamaLogs: "Ollama server logs",
      pfPulling: "Downloading {pct}%",
      pfLoaded: "Loaded in memory",
      pfInstalledSleep: "Installed (sleeping)",
      pfNotInstalled2: "Not installed",
      pfDownloading: "Downloading...",
      pfPullError: "Download error: {err}",
      pfPulling2: "Downloading {pct}",
      pfStartFirst: "First click <b>Start local AI server (Ollama)</b> above and wait until it is active.",
      pfStopVram: "Stop (free VRAM)",
      pfPullModel: "Download model",
      pfAddProfile: "Add profile",
      pfDefaultModel: "Default model",
      pfAddress: "Address",
      pfExecution: "Execution",
      pfSandboxIn: "Isolated sandbox · signed in",
      pfNeedLogin: "Account sign-in needed",
      pfAgentsColon: "Agents:",
      pfNoAgentsLinked: "no agents linked yet",
      pfEnableClaude: "Enable the Claude subscription",
      pfSignInConnect: "Sign in / Connect",
      pfReconnect: "Reconnect",
      pfEditEndpoint: "Edit endpoint",
      pfCheckTitle: "Check the connection manually",
      pfCheck: "Check",
      pfNoProfileTitle: "You have no AI profile connected yet",
      pfNoProfileText: "Add Claude Code, OpenAI Codex, Google Antigravity or connect a local Ollama model above.",
      pfAddFirst: "Add the first AI profile",
      stReady: "Ready",
      stLoginNeeded: "Sign-in needed",
      stSubNeeded: "Subscription needed",
      stNotSet: "Not set up",
      stDisabled: "Disabled",
      stNoSandbox: "Sandbox not available",
      stCheckState: "Check status",
      stQueued: "Queued",
      stError: "Error",
      stRejected: "Rejected",
      openChat: "Open chat",
      newTaskBtn: "New task",
      maNeedProfileTitle: "Add an AI profile first",
      maAddFirstProfile: "Add the first profile",
      maAgentName: "Agent name",
      maNameHint: "e.g. Claude DevOps, Qwen3 coder, Assistant",
      maDescHint: "What is this agent for? (e.g. You are an experienced Rust & TrueNAS engineer. Answer clearly in English.)",
      maDescNote: "The agent uses this description for its role and answers.",
      maEffLow: "Low (fast, fewer tokens)",
      maEffMed: "Medium (balanced)",
      maEffHigh: "High (deeper reasoning)",
      maEffMax: "Maximum (the hardest tasks)",
      maSandboxOptional: "Sandbox desktop (optional)",
      maVaults: "Obsidian vaults",
      maCreateAgent: "Create agent",
      maTaskDesc: "Task description",
      maTaskHint: "What should the agent do?",
      maRequireApproval: "Require manual approval",
      mcClaudeDefault: "Default model (Claude CLI, always the newest)",
      mcSonnet: "Claude Sonnet (always the newest, updated automatically)",
      mcOpus: "Claude Opus (always the newest, updated automatically)",
      mcHaiku: "Claude Haiku (always the newest, updated automatically)",
      mcCodexDefault: "Profile default model (Codex CLI)",
      mcGpt53: "GPT-5.3 Codex (recommended for code)",
      mcGpt52: "GPT-5.2 (general)",
      mcO4: "o4-mini (fast reasoning)",
      mcAgDefault: "Profile default model (Antigravity)",
      mcGemPro: "Gemini 2.5 Pro (recommended)",
      mcGemFlash: "Gemini 2.5 Flash (fast)",
      mcProfileDefault: "Profile default model ({model})",
      mcProfileDefaultBare: "Profile default model",
      mcInstalled: "{name} · installed",
      mcLocalOllama: "{tag} (local Ollama)",
      toLimitsFail: "Could not read the limits: {err}",
      toLoginCancelled: "Sign-in cancelled",
      toTaskApproved: "Task approved",
      toTaskRejected: "Task rejected",
      toAutoOllama: "Setting up Ollama automatically with {gpu} GPU acceleration...",
      toAutoGpuFail: "Automatic GPU start failed: {err}",
      toOllamaFail: "Starting Ollama failed: {err}",
      toOllamaStopped: "Local AI server (Ollama) stopped; all VRAM and RAM are freed",
      toPasskeyHttps: "A passkey needs HTTPS or localhost in the browser.",
      toPasskeyAdded: "Passkey added!",
      toPasskeyRemoved: "Passkey removed",
      toEnterPassword: "Enter the password",
      toEnterPasswordCode: "Enter the password and the 6-digit code",
      toVaultRemoved: "Obsidian vault removed",
      toLibRemoved: "Item removed from the library",
      toBackupCreating: "Creating a backup (SQLite online backup)...",
      toBackupDone: "Backup created!",
      toMachineRevoked: "Machine revoked",
      toSessionCreated: "New session created",
      toClaudeEnabled: "Claude subscription enabled; the profile is ready!",
      toTokenRevoked: "Token revoked",
      toSignedOut: "Signed out",
      toDeskSaved: "Sandbox desktop saved on the server",
      toMainAgentSaved: "Main agent for the main chat saved",
      toOrgCreated: "Organization created!",
      toUserAdded: "User {name} ({role}) added",
      toPullBg: "The download of {model} runs in the background; you can switch tabs!",
      toPullErr: "Download error: {err}",
      toPasteCode: "Paste the confirmation code",
      toCodeSent: "Code sent; checking the sign-in...",
      toSignInFirst: "Sign in first under Security",
      toEndpointUpdated: "Endpoint updated",
      toDeptCreated: "Department created",
      toMembersSaved: "Department members saved",
      toDeskCreating: "Creating the virtual desktop \"{label}\"...",
      toDeskStarting: "The desktop \"{label}\" is starting in the background; the Manage button appears by itself!",
      toMachineAdded: "Machine added",
      toVaultCreated: "Obsidian vault created",
      toVaultAccessSaved: "Vault access saved",
      toSkillNeeded: "Upload an .md file or paste the skill content.",
      toSkillSaved: "Universal Obsidian skill saved!",
      toPluginNeeded: "Upload a file or enter the skill/plugin content.",
      toLibAdded: "Added to the universal library!",
      toAssignSaved: "Assignments saved",
      toAgentVaultsUpdated: "Agent vaults & skills updated",
      toAgentCreated: "Agent \"{name}\" created!",
      toAgentSettingsSaved: "Agent settings saved!",
      toTaskSubmitted: "Task submitted",
      toCharterSaved: "Charter saved",
      toMessagePosted: "Message posted",
      toBudgetSaved: "Weekly budget saved on the server",
      toDashSaved: "React dashboard saved on the server",
      toSettingsSaved: "Settings saved",
      toEffortSet: "Effort set to {effort}",
      seOrg: "Organization",
      seRole: "Role",
      seMainSettings: "Main chat & settings",
      seDefaultAgent: "Default agent (main chat)",
      seAnswerLang: "Answer language",
      seLangSl: "Slovenian (sl)",
      seDetail: "Answer detail",
      seBrief: "Short (brief)",
      seBalanced: "Balanced",
      seDetailed: "Detailed",
      seSave: "Save settings",
      seAddPasskey: "Add passkey",
      seHttpNote: "Note: the browser needs HTTPS (or localhost) for a WebAuthn passkey. Over plain HTTP you can use TOTP 2FA on the right.",
      seRemove: "Remove",
      seNoPasskey: "You have no passkey yet. Click <b>+ Add passkey</b> to sign in with a fingerprint, Face ID or YubiKey as 2FA.",
      seTotpTitle: "TOTP 2FA (authenticator app)",
      seTotpNote: "Also works over local HTTP (e.g. Google Authenticator, 1Password, Apple Passwords).",
      seSecretKey: "<b>Secret key (enter it in the authenticator):</b>",
      seYourPassword: "Your password",
      seSixDigit: "6-digit code from the app",
      seTotpConfirm: "Confirm and turn on TOTP 2FA",
      seTotpPass: "Password to turn on TOTP 2FA",
      seTotpOn: "Turn on TOTP 2FA",
      seNoUsers: "The user list is not available.",
      seUsers: "Users and permissions",
      seAddUserTitle: "Add a new user",
      seUserHint: "Username (e.g. ana)",
      sePassHint: "Password (at least 12 characters)",
      seRoleMember: "member",
      seRoleAdmin: "admin",
      seRoleReader: "reader",
      seRoleGuest: "guest",
      seScopeWrite: "write",
      seScopeAdmin: "admin (full access)",
      seScopeRead: "read (read only)",
      seAddUser: "Add user",
      seTokens: "Active sign-in tokens",
      seRevoke: "Revoke",
      seNoTokens: "No token data.",
      tkTraceEmpty: "When you submit a task or message an agent, the run appears here.",
      usRefresh: "Refresh",
      usSubLimits: "Subscription limits",
      usSubNote: "The client of each profile (Claude Code, Codex) reports the percentages. Botbook does not estimate them from tokens.",
      usOwnBudget: "Own weekly token budget (optional)",
      usRecorded: "Recorded in 7 days: <b class=\"num\">{n}</b>{of} tokens.",
      usOfLimit: " of {limit} ({pct} %)",
      us7dBudget: "7-day budget:",
      usSaveServer: "Save on the server",
      usInefficiency: "Inefficiency signals",
      usNoAttempts: "No recorded attempts.",
      ovQuickStart: "Quick start in 3 steps",
      ovQuickText: "Connect your first AI account or local Ollama model and start a chat with an agent.",
      ovAddProfile: "Add an AI profile",
      ovAddAnother: "Add another",
      ovAgentText: "Set a name, a role description, a specific model and the reasoning level.",
      ovAddNew: "Add a new one",
      ovStartChat: "Start a conversation",
      ovChatText: "Chat with an agent or give it a virtual desktop and a vault.",
      ovOpenMain: "Open the main chat",
      ovAgentsProfiles: "Agents & profiles",
      ovAvgTps: "{n} tok/s average",
      ovWindow: "sliding 5-minute window",
      ovDesktops: "Virtual desktops",
      ovTasksSessions: "Tasks & sessions",
      ovAwaiting: "{n} awaiting approval",
      ovSessions: "{n} chat sessions",
      ovNoProfiles: "You have not added an AI profile yet. Add the first one under <b>Models & Profiles</b>.",
      ovAwaitingTasks: "Tasks waiting for approval",
      ovIsolation: "Agent isolation",
      ovRoomsBridges: "Rooms & bridges",
      ovCounts: "{rooms} rooms · {bridges} bridges",
      ov7dTokens: "7-day token use",
      ovNoMessages: "No messages yet. Open the <b>Main chat</b> and start a conversation.",
      lmWin5h: "5 h",
      lmWinWeek: "Week",
      lmWinWeekModel: "Week · {scope}",
      lmWinOther: "Window",
      lmResets: "resets {when}",
      lmLoginNeeded: "Sign-in needed",
      lmNoLimitsReported: "This sign-in does not report limits",
      lmUnavailable: "Limits are not available",
      lmReading: "reading limits…",
      lmNotRead: "limits not read yet",
      lmAddProfile: "Add a Claude Code or Codex profile to see the subscription limits here.",
      lmSetupToken: "The profile is linked with a <code>setup-token</code>, which may not read limits. Sign in through the browser to get percentages.",
      lmReLogin: "The client asks for a new sign-in. Until you sign in, tasks of this profile fail.",
      lmAsking: "Asking the client for limits (up to a minute)…",
      lmNoReport: "The client reported no limits.",
      lmNotReadCap: "Limits not read yet.",
      lmReadingCap: "Reading…",
      lmRefresh: "Refresh limits",
      lmOllamaStarting: "Ollama is starting · {pct}%",
      lmCachedTokens: "{n} tokens",
      mcDesktopsRemote: "Desktops & remote",
      mcBridges: "Bridges between organizations",
      mcTelegram: "Telegram channels",
      mcTitle: "Desktops & remote access",
      mcSub: "One click to a remote desktop in the browser, a system overview and SQLite backups.",
      mcAddDesktop: "Add desktop",
      mcActive: "Active desktops",
      mcRunnerReady: "Runner ready",
      mcRunnerIdle: "Runner inactive",
      mcHttp: "HTTP requests",
      mcTasksSessions: "{tasks} tasks · {sessions} sessions",
      mcBackups: "Backups",
      mcVirtual: "Virtual desktops & screen sharing",
      mcVirtualNote: "Isolated Ubuntu XFCE desktops. Click <b>Manage</b> next to a desktop for instant remote screen control in the browser.",
      mcReady: "● Desktops ready",
      mcRunnerDown: "Runner not reachable",
      mcRunnerOff: "Off (BOTBOOK_DESKTOP_RUNNER_ENABLED=1)",
      mcStarting: "Starting...",
      mcActiveState: "Active",
      mcStartBtn: "▶ Start",
      mcNetwork: "Network",
      mcStop: "Stop",
      mcDelete: "Delete",
      mcLogs: "Desktop logs",
      mcNoDesk: "You have not created a virtual desktop yet",
      mcNoDeskOn: "Create an isolated Ubuntu desktop and connect to it with one click directly in the browser.",
      mcNoDeskOff: "Start the server with <code>BOTBOOK_DESKTOP_RUNNER_ENABLED=1</code> to create and remotely control virtual desktops.",
      mcCreateFirst: "Create the first desktop",
      mcBackupsTitle: "Backups (SQLite online backup API)",
      mcBackupsNote: "Stored safely under DATA_DIR without stopping the server, with an automatic integrity_check.",
      mcBackupNow: "Create a backup now",
      mcNoBackups: "No backups yet. Click the button above for the first one.",
      mcSandbox: "Isolation (sandbox)",
      mcMaxAgents: "Max. agents",
      mcGpuServer: "Local GPU / VRAM server",
      mcAutoOff: "Automatic shutdown",
      mcAdvanced: "Advanced: registered desktop nodes ({n})",
      mcNode: "Node",
      mcRevokeNode: "Revoke",
      mcNoBridges: "No linked bridges.",
      mcOffDefault: "Off by default.",
      dbTitle: "Custom React dashboard of the agent",
      dbSub: "Each agent can have its own React dashboard in a safe isolated sandbox (sandbox iframe).",
      dbTemplate: "Load a React template",
      dbLive: "Live preview (sandbox=\"allow-scripts\")",
      dbNameHint: "Dashboard name",
      dbRefreshPreview: "Refresh preview",
      vtTitle: "Vaults & skills",
      vtSub: "Universal Obsidian vaults, a shared Obsidian skill and a library of skills and plugins that people or agents can add and assign.",
      vtReadOnly: "Read only",
      vtReadWrite: "Read & write",
      vtNotAssigned: "Not assigned to agents yet",
      vtEditAccess: "Edit access",
      vtNoVaults: "You have no Obsidian vault yet. Create one below; it is stored in <code>/data/vaults/...</code> or on a chosen path under <code>/hdd/...</code>.",
      vtVaultNameAria: "Vault name",
      vtVaultNameHint: "Vault name (e.g. Company Wiki)",
      vtPathAria: "Vault path",
      vtPathHint: "Path (empty = /data/vaults/<name>, or e.g. /hdd/obsidian)",
      vtDescAria: "Vault description",
      vtDescHint: "Short description of the content",
      vtModeAria: "Access mode",
      vtOptRw: "Read and write (read_write)",
      vtOptRo: "Read only (read_only)",
      vtCreate: "Create vault",
      vtUniSkill: "Universal Obsidian skill",
      vtUniNote: "Upload one shared Obsidian skill (<code>.md</code> / <code>.txt</code>) that all agents with access to Obsidian vaults use automatically.",
      vtUniNone: "The universal Obsidian skill is not uploaded yet.",
      vtSkillNameAria: "Skill name",
      vtSkillNameHint: "Skill name",
      vtSkillFileAria: "Skill file",
      vtSkillContentAria: "Skill content",
      vtSkillContentHint: "Or paste the content of the Obsidian skill directly here...",
      vtSaveUni: "Save / upload the universal Obsidian skill",
      vtLibNote: "A shared library of skills and plugins that users or agents can add and assign to any agent when creating or editing it.",
      vtAddedBy: "Added by: <b>{name}</b>",
      vtAssign: "Assign to agents",
      vtLibEmpty: "The library is empty. Add the first universal skill or plugin below.",
      vtAddUni: "+ Add a universal skill or plugin",
      vtKindAria: "Type",
      vtOptSkill: "Skill (instructions .md)",
      vtOptPlugin: "Plugin (tool / .json)",
      vtNameAria: "Name",
      vtNameHint: "Name (e.g. GitHub PR Reviewer, PDF Parser)",
      vtDescAria2: "Description",
      vtDescHint2: "Short description of what it is for",
      vtFileAria: "File",
      vtContentAria: "Content",
      vtContentHint: "Skill content or plugin configuration (or upload a file above)...",
      vtAddLib: "Add to the universal library",
      vtNewVault: "+ New Obsidian vault",
      rtMetrics: "Metrics",
      rtTasks: "Tasks (",
      rtSpeed: "Speed",
      rtTokens5h: "5h tokens",
      rtNoTasks: "This agent has no tasks right now.",
      dbReactError: "Error in the React code: ",
      dbSyntaxError: "Syntax error: ",
      dbDefineApp: "Define function App({ data }) { ... }",
      mdProfileNote: "After saving, the sign-in for this account opens. You then choose the exact model (e.g. <b>Claude Opus 4.6</b>, <b>Claude Sonnet 4.6</b>, <b>GPT-5.3 Codex</b>, <b>Gemini 2.5 Pro</b>) and the role description for each agent separately.",
      mdDeptName: "Department name",
      mdDeptNameHint: "e.g. Development, Sales, Support",
      mdDescOptional: "Description (optional)",
      mdDeptDescHint: "What does this department take care of?",
      mdDeskName: "Desktop name",
      mdDeskNameHint: "e.g. development, office, marketing",
      mdCpus: "CPU cores",
      mdPort: "Port (HTTPS VNC)",
      mdDeskNote: "Starts an isolated Ubuntu XFCE desktop with a direct <b>Open desktop (Remote)</b> button in the browser.",
      mdCreateStart: "Create and start the desktop",
      mdMachineLabel: "Machine label",
      mdMachineHint: "e.g. MacBook Pro, Windows GPU PC, Linux server",
      mdMachineNote: "Works the same on macOS, Windows and Linux; it registers an approved machine node in the organization.",
      mdLoggedIn: "Signed in to {name}!",
      mdLoginSaved: "The sign-in is stored in the isolated profile folder under <code>/data</code>.",
      mdFinish: "Finish",
      mdCheckDriver: "Check that the CLI driver is available in the environment and try again.",
      mdRetry: "Try again",
      mdCancel: "Cancel",
      mdStep1: "<b>Step 1:</b> Open the provider sign-in page and confirm the sign-in:",
      mdOpenAuth: "Open the sign-in page (OAuth)",
      mdDeviceCode: "Device code",
      mdCopyCode: "Copy code",
      mdRenewNote: "This sign-in renews itself and reports limits. You can also paste a <code>sk-ant-oat…</code> token from <code>claude setup-token</code> into the same field, but it reports no limits.",
      mdSaveSend: "Save / Send",
      mdPreparing: "Preparing the sign-in link (OAuth / device code)... Please wait a few seconds.",
      mdLoginFail: "The sign-in could not be started: {err}",
      mdSandboxNote: "Note: the Claude/Codex CLI sign-in needs a supported Linux sandbox environment (user namespaces). If the sandbox is disabled in k3s, you can use an OpenAI / Anthropic API key through <code>openai_endpoint</code> or a local Ollama model.",
      mdNewDept: "New department",
      mdAddMachine: "Add a machine / desktop",
      ixSetupChip: "First run · web setup",
      ixOrgName: "Organization name",
      ixOrgHint: "e.g. My team",
      ixOwnerName: "Owner username",
      ixConfirmPass: "Confirm password",
      ixCreateOrg: "Create the organization and enter", ixSetupToken: "Setup token (from the container log)",
      ixToggleNav: "Collapse or expand the menu",
      ixBgTasks: "Active background tasks",
      ixQuickAgent: "Quickly create a new agent",
      ixTpmTitle: "Tokens per minute (TPM) and generation speed",
      ixAnimTitle: "Turn animations on or off",
      ixAnimAria: "Animations",
      ixMainNav: "Main navigation",
      ixMobileNav: "Mobile navigation",
      err_unauthorized: "Authentication required",
      err_second_factor_required: "A second step is required: a passkey, an authenticator code or a recovery code",
      err_forbidden: "Access denied",
      err_not_found: "Not found",
      err_conflict: "Conflicting request",
      err_invalid_input: "Invalid input",
      err_storage_error: "Storage error",
      err_audit_invalid: "Audit verification failed",
      err_driver_unavailable: "Agent driver unavailable",
      err_quota_exhausted: "The selected profile has exhausted its available quota",
      err_rate_limited: "Too many attempts; try later",
      err_channel_unavailable: "Channel unavailable",
      err_service_stopping: "The server is stopping",
      err_sandbox_unavailable: "This host does not provide the required execution isolation",
      err_subscription_required: "Enable subscription access for your own provider profile",
      err_provider_login_required: "Connect your provider account for this profile",
      err_runtime_check_required: "Check this profile's connection and runtime status",
      err_profile_busy: "This profile is connecting or running another task",
      err_profile_probe_failed: "The profile status could not be read; the task will be tried again",
      err_approval_rejected: "The task approval was rejected",
      rmTaskWaits: "A task waits for your approval",
      rmNoDesc: "No description.",
      rmLive: "Live",
      rmLast: "Last",
      rmError: "Error: {err}",
      rmCreateBackup: "Create backup",
      rmPickModel: "Pick a specific model for Claude, Codex, Antigravity or local Ollama, or leave the default.",
      rmOllamaGpu: "Local AI server (Ollama + {gpu} GPU) is starting...",
      rmOllamaCpu: "Local AI server (Ollama CPU/RAM) is starting...",
      rmNoPubKey: "The browser does not support exporting the public key (getPublicKey).",
      rmNoPasskeyKey: "The passkey public key is not available.",
      rmAccessMode: "Access mode",
      rmPullStart: "Starting the download...",
      rmLoadVram: "Loading into VRAM...",
      rmShutting: "Shutting down...",
      rmPullBegin: "Starting the model download in the background...",
      rmLoadModel: "Loading the model into VRAM...",
      rmFreeVram: "Freeing VRAM...",
      rmPullBg: "The model download runs in the background; you can browse other tabs!",
      rmLoaded: "Model loaded into VRAM",
      rmUnloaded: "Model stopped, VRAM freed",
      rmEnabling: "Enabling...",
      rmSetupError: "Setup error: {err}",
      rmStopping: "Stopping...",
      rmDeleting: "Deleting...",
      rmCustomModel: "Enter a custom model...",
      rmProviders: "Claude Code, Codex, Antigravity or a local Ollama model.",
      rmAgentSessions: "Agent sessions",
      rmSessions: "Sessions",
      rmLastFailed: "The last task failed",
      rmProcessing: "Working on a task",
      rmStopZero: "Stop (0 RAM/VRAM)",
      rmSecureLogin: "Starting a secure sign-in session in the isolated profile...",
      rmAddProfileFirst: "Add at least one profile (Claude Code, Codex, Antigravity or a local Ollama model) before creating an agent.",
      rmSignInTitle: "Sign in to the dashboard",
      rmFirstRun: "First run · create organization",
      lxLocalOllama: "Local / Ollama",
      lxSignInAgain: "Sign in again",
      lxNeedsLogin: "Profile {name} needs a sign-in",
      lxAgentsBlocked: "Its agents cannot work until it is signed in.",
      lxEffLow: "Low",
      lxEffMed: "Medium",
      lxEffHigh: "High",
      lxEffMax: "Maximum",
      lxCheckGpu: "Checking the GPU...",
      lxSetupGpu: "Setting up the GPU...",
      lxAutoGpu: "Set up automatically with GPU",
      lxPassthrough: "GPU passthrough active",
      lxActiveVram: "Active in VRAM: {gb} GB",
      lxZeroVram: "0 GB in VRAM",
      lxUseGpu: "Use the GPU (VRAM + RAM offload)",
      lxManage: "Manage",
      lxEndpointOpt: "openai_endpoint (local Ollama / Qwen3 / vLLM)",
      lxCliProfile: "CLI profile",
      lxAgentDashboard: "Agent dashboard",
      lxNamePasskey: "Name your passkey (e.g. MacBook Touch ID, iPhone Face ID):",
      lxMyPasskey: "My passkey",
      lyBack: "‹ Back to the overview",
      lyAgentList: "Agent list",
      lyRecentChats: "Recent conversations",
      lyAutoCollab: "Automatic collaboration",
      lyLocalModels: "Local models",
      lyAutoLoad: "Models load on demand and shut down after 5 minutes of inactivity.",
      lyPullHint: "Download any Ollama model (e.g. qwen3:8b, llama3.2:3b, hf.co/...)",
      lyAgentsWithAccess: "Agents with access",
      lyDeptsWithAccess: "Departments with access",
      lyAssignedAgents: "Assigned agents",
      lyAssignedDepts: "Assigned departments",
      lyCheckingLogin: "Checking the sign-in...",
      lySavingProfile: "Saving the profile...",
      lyCreatingDesk: "Creating the desktop...",
      lyCreatingAgent: "Creating the agent...",
      lzCopy: "Copy",
      lzModelHint: "e.g. claude-opus-4-6, gpt-5.3-codex, qwen3:8b",
      lzProfile: "Profile",
      lzAgents: "Agents",
      lzModels: "Models",
      lzDesktops: "Desktops",
      lzWorking: "Working",
      lzNeedsAttention: "Needs attention",
      lzMailbox: "Mailbox",
      lzMailboxOn: "{mailbox} on {host}",
      lzChecking: "Checking...",
      lzProfileReady: "{name} is ready!",
      lzSaving: "Saving..."
    }
  };

  const DEFAULT_PRESETS = [
    {
      id: "qwen3-coder-30b-a3b-q5_k_m",
      display_name: "Qwen3-Coder-30B-A3B-Instruct (Q5_K_M)",
      model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M",
      quantization: "Q5_K_M",
      default_origin: "http://127.0.0.1:8080",
      context_window: 65536
    },
    {
      id: "qwen3.6-35b-a3b",
      display_name: "Qwen3.6-35B-A3B",
      model: "Qwen3.6-35B-A3B",
      quantization: "Q5_K_M",
      default_origin: "http://127.0.0.1:8080",
      context_window: 65536
    }
  ];

  const state = {
    lang: savedLang(),
    view: "main_chat",
    setupInitialized: true,
    navCollapsed: false,
    noAnim: false,
    token: null,
    orgId: null,
    userName: "",
    orgName: "Botbook",
    roleLabel: "",
    actor: null,
    presets: [],
    selectedWorldNode: null,
    mainChatAgentId: null,
    selectedSessionAgentId: null,
    activeSessionId: null,
    activeRoomId: null,
    worldZoom: 1,
    worldPanX: 0,
    worldPanY: 0,
    users: [],
    backups: [],
    serverMetricsText: "",
    deskAssignments: {},
    activeRemoteSessions: [],
    providerLimits: {
      claude_cli: { label: "Claude" },
      codex_cli: { label: "Codex" },
      antigravity_cli: { label: "Google" }
    },
    dashboardAgentId: null,
    agentDashboardDoc: { title: "", enabled: false, code: "" },
    agentDashboardLoadedFor: null,
    sessions: [],
    rooms: [],
    roomMessages: [],
    roomQuestions: [],
    questionsLoadedRoom: null,
    roomQuestionsBefore: null,
    questionsNextBefore: null,
    questionSubmissions: {},
    questionExpiryTimer: null,
    questionLoadError: false,
    charter: { purpose: "", instructions: "", revision: 0 },
    node: { node_id: null, label: "" },
    departments: [],
    scheduledTasks: [],
    proactivity: null,
    bridges: [],
    telegramChannels: [],
    mailRules: [],
    webhooks: [],
    remoteNodes: [],
    desktopContainers: { enabled: false, docker_reachable: false, containers: [] },
    tokens: [],
    preferences: { preferred_language: "sl", response_detail: "balanced", revision: 0 },
    orgBudget: null,
    orgBudgetUsage: null,
    inefficiency: null,
    runtimeCaps: null,
    localModelsStatus: null,
    ollamaRuntime: { state: "stopped", progress_percent: 0, message: "", logs: "" },
    ollamaPollTimer: null,
    localModelBusy: null,
    useGpu: false,
    gpuVendor: "nvidia",
    vaultsState: { vaults: [], universal_skill: null },
    letta: null,
    plugins: null,
    catalogItems: [],
    agentEfforts: {},
    webOff: [],
    webFetchOn: null,
    agentModels: {},
    agentActivity: {},
    limits: {},
    limitsAsked: {},
    limitsPending: {},
    limitsLoading: false,
    worldFeed: {},
    worldLoading: false,
    worldLoadedAt: 0,
    worldFitted: false,
    worldDesks: true,
    proactivePolicy: null,
    agentDirectory: {},
    profileRuntimeCache: {},
    chatThinking: null,
    chatThinkingTimer: null,
    bgActivityTargetView: "profiles",
    passkeys: [],
    trash: [],
    totpEnrollment: null,
    taskFilter: "all",
    sseController: null,
    sseRetryTimer: null,
    sseRetryDelay: 2000,
    tpmSeries: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    chatMessages: [],
    messagesSessionId: null,
    chatDrafts: {},
    chatSending: false,
    chatSendRetries: {},
    profiles: [],
    agents: [],
    tasks: [],
    attempts: []
  };

  // The chosen language survives a reload; anything but "en" means Slovenian.
  function savedLang() { try { return localStorage.getItem("botbook_lang") === "en" ? "en" : "sl"; } catch (_) { return "sl"; } }
  function switchLang() {
    state.lang = state.lang === "sl" ? "en" : "sl";
    try { localStorage.setItem("botbook_lang", state.lang); } catch (_) {}
    document.documentElement.lang = state.lang;
  }
  const initialState = JSON.stringify(state);
  let refreshGeneration = 0;
  let messageGeneration = 0;
  let questionGeneration = 0;

  const SESSION_KEY = "botbook_session_v1";

  // Secrets from a password and passkey sign-in; with one, this browser may sign in with the passkey alone.
  const DEVICES_KEY = "botbook_trusted_devices";
  function trustedDevices() {
    try { const v = JSON.parse(localStorage.getItem(DEVICES_KEY) || "{}"); return v && typeof v === "object" ? v : {}; } catch (_) { return {}; }
  }
  function rememberDevice(username, secret) {
    const all = trustedDevices();
    if (secret) all[username] = secret; else delete all[username];
    try { localStorage.setItem(DEVICES_KEY, JSON.stringify(all)); } catch (_) {}
  }

  function saveSession() {
    try {
      if (state.token && state.orgId) {
        localStorage.setItem(SESSION_KEY, JSON.stringify({
          token: state.token,
          orgId: state.orgId,
          userName: state.userName || "",
          view: state.view || "main_chat"
        }));
      } else {
        localStorage.removeItem(SESSION_KEY);
      }
    } catch (_) {}
  }

  // The last answer to each read, so a failed or rate limited GET does not replace real data with nothing.
  const lastRead = new Map();
  const neverRead = new Set();
  let readWarnedAt = 0;
  // Forms which send a complete selection must not be built from a list that never arrived.
  const FULL_SET_FORMS = ["dept-members-form", "agent-access-form", "user-access-form", "letta-links-form", "plugin-links-form", "vault-assign-form", "catalog-assign-form", "agent-resources-form"];
  const loadIncomplete = () => ["profiles", "agents", "departments", "vaults", "catalog", "access"]
    .some((tail) => neverRead.has(`${state.token} /v1/orgs/${state.orgId}/${tail}`));
  function refuseIncomplete() {
    if (!loadIncomplete()) return false;
    showToast(tr("loadIncomplete"), "bad");
    refreshFromApi();
    return true;
  }

  function clearSession() {
    lastRead.clear();
    neverRead.clear();
    stopSse();
    stopChatThinking();
    stopCliLoginPoll();
    if (state.ollamaPollTimer) clearTimeout(state.ollamaPollTimer);
    if (state.questionExpiryTimer) clearTimeout(state.questionExpiryTimer);
    const { lang, setupInitialized } = state;
    const fresh = JSON.parse(initialState);
    // Keys added after start (builder mode, open design, coding form) must not reach the next user.
    for (const key of Object.keys(state)) if (!(key in fresh)) delete state[key];
    Object.assign(state, fresh, { lang, setupInitialized });
    refreshGeneration += 1;
    messageGeneration += 1;
    questionGeneration += 1;
    closeModal();
    try { localStorage.removeItem(SESSION_KEY); } catch (_) {}
  }

  function restoreSession() {
    try {
      const raw = localStorage.getItem(SESSION_KEY);
      if (!raw) return false;
      const saved = JSON.parse(raw);
      if (saved && saved.token && saved.orgId) {
        state.token = saved.token;
        state.orgId = saved.orgId;
        state.userName = saved.userName || "";
        if (saved.view) state.view = saved.view;
        return true;
      }
    } catch (_) {}
    return false;
  }

  function b64uToBytes(s) {
    const pad = s.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((s.length + 3) % 4);
    const bin = atob(pad);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  function bytesToB64u(buf) {
    const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
    let bin = "";
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }

  // {name} placeholders in a catalog text are replaced from vars.
  function tr(key, vars) {
    const text = (T[state.lang] && T[state.lang][key]) || T.sl[key] || key;
    return vars ? text.replace(/\{(\w+)\}/g, (m, name) => (name in vars ? String(vars[name]) : m)) : text;
  }

  // The server writes these in Slovenian. Known ones are shown in English; anything else passes through.
  const SERVER_TEXT = [
    ["Claude profil ni prijavljen — odpri Modeli & Profili in vstavi Claude token.", "The Claude profile is not signed in. Open Models & Profiles and paste a Claude token."],
    ["Claude profil nima omogočenega soglasja za naročnino — odpri Modeli & Profili in klikni ✓ Omogoči Claude naročnino.", "The Claude profile has no subscription consent. Open Models & Profiles and click Enable Claude subscription."],
    ["Profil zahteva potrditev naročnine — odpri Modeli & Profili in klikni ✓ Omogoči Claude naročnino.", "The profile needs subscription consent. Open Models & Profiles and click Enable Claude subscription."],
    ["Profil ni prijavljen — odpri Modeli & Profili in poveži račun.", "The profile is not signed in. Open Models & Profiles and connect the account."],
    ["AI ponudnik ali lokalni Ollama strežnik trenutno ni dosegljiv — preveri status pod Modeli & Profili.", "The AI provider or local Ollama server cannot be reached. Check the status under Models & Profiles."],
    ["AI ponudnik ali lokalni Ollama strežnik ni bil dosegljiv ali pa model ni odgovoril.", "The AI provider or local Ollama server could not be reached, or the model did not answer."],
    ["Profil ni pripravljen za izvedbo — preveri Modeli & Profili.", "The profile is not ready to run. Check Models & Profiles."],
    ["Napaka profila", "Profile error"],
    ["Profil ni na voljo", "The profile is not available"],
    ["Usmerjanje profila ni na voljo ({}).", "Profile routing is not available ({})."],
    ["Lokalni model {} ni vrnil uporabnega odgovora — preveri, ali je nameščen in ali Ollama teče (Modeli & Profili). Podrobnosti so v docker logs.", "Local model {} returned no usable answer. Check that it is installed and Ollama is running (Models & Profiles). Details are in docker logs."],
    ["Napaka pri izvedbi ({}).", "The run failed ({})."],
    ["Izoliran CLI sandbox ni na voljo.", "The isolated CLI sandbox is not available."],
    ["Prijava ponudnika je potekla ali je bila preklicana. Odpri Modeli & Profili in profil znova poveži.", "The provider sign-in expired or was revoked. Open Models & Profiles and connect the profile again."],
    ["k3s CLI sandbox ni na voljo.", "The k3s CLI sandbox is not available."],
    ["Ni bilo mogoče zagnati izoliranega k3s CLI poda.", "The isolated k3s CLI pod could not be started."],
    ["CLI pod ni uspel (faza: {}).", "The CLI pod failed (phase: {})."],
    ["CLI pod ni uspel ({}): {}", "The CLI pod failed ({}): {}"],
    ["Povezujem s Claude...", "Connecting to Claude..."],
    ["Pišem odgovor...", "Writing the answer..."],
    ["Razmišljam...", "Thinking..."],
    ["Agent razmišlja...", "The agent is thinking..."],
    ["Claude razmišlja...", "Claude is thinking..."],
    ["Zaganjam izoliran k3s pod...", "Starting an isolated k3s pod..."],
    ["Uporabljam {}...", "Using {}..."],
    ["AMD GPU zaznan (k3s amd.com/gpu)", "AMD GPU detected (k3s amd.com/gpu)"],
    ["AMD GPU zaznan ({})", "AMD GPU detected ({})"],
    ["NVIDIA GPU zaznan ({})", "NVIDIA GPU detected ({})"],
    ["GPU naprava zaznana (/dev/dri — omogoči AMD ROCm ali preveri /dev/kfd)", "GPU device detected (/dev/dri). Enable AMD ROCm or check /dev/kfd."],
    ["GPU ni zaznan v kontejnerju (CPU način; za AMD deli /dev/dri in /dev/kfd)", "No GPU detected in the container (CPU mode; for AMD share /dev/dri and /dev/kfd)"],
    ["Ollama strežnik ustavljen", "Ollama server stopped"],
    ["GPU aktiven ({}) · model je večji od VRAM, del je v sistemskem RAM", "GPU active ({}) · the model is larger than VRAM, part of it is in system RAM"],
    ["GPU aktiven ({} · 100% v VRAM)", "GPU active ({} · 100% in VRAM)"],
    ["Hibridni GPU + RAM ({}% VRAM / {}% RAM)", "Hybrid GPU + RAM ({}% VRAM / {}% RAM)"],
    ["CPU način (0% v VRAM)", "CPU mode (0% in VRAM)"],
    ["Seja zagnana z GPU ({}) · čaka model", "Session started with GPU ({}) · waiting for a model"],
    ["Seja zagnana brez GPU (CPU način)", "Session started without GPU (CPU mode)"],
    ["Visoka temperatura (>85 °C — možen thermal throttling)", "High temperature (>85 °C, thermal throttling possible)"],
    ["Visoka zasedenost RAM (>90%)", "High RAM use (>90%)"],
    ["Visoka obremenitev CPU", "High CPU load"],
    ["GPU je na voljo, vendar seja teče na CPU — vklopi GPU", "A GPU is available but the session runs on the CPU. Turn the GPU on."],
    ["Brez omejitev", "No limits"],
    ["Lokalni runtime ni vklopljen.", "The local runtime is not turned on."],
    ["k3s API ni dosegljiv.", "The k3s API cannot be reached."],
    ["Ollama strežnik še ni ustvarjen.", "The Ollama server has not been created yet."],
    ["Ollama strežnik je ustavljen (klikni Zaženi).", "The Ollama server is stopped (click Start)."],
    ["Ollama strežnik je ustavljen (0 RAM/VRAM).", "The Ollama server is stopped (0 RAM/VRAM)."],
    ["Aktiven (k3s {} ready)", "Running (k3s {} ready)"],
    ["Napaka pri zagonu: {}", "Start failed: {}"],
    ["Prenašam Ollama sliko / zaganjam pod...", "Downloading the Ollama image / starting the pod..."],
    ["Se prižiga: {}", "Starting: {}"],
    ["Kontejner teče, čakam na pripravljenost HTTP API...", "The container is running, waiting for the HTTP API..."],
    ["Ustvarjam Ollama pod v k3s...", "Creating the Ollama pod in k3s..."],
    ["Ollama kontejner teče", "The Ollama container is running"],
    ["Ollama kontejner še ni zagnan.", "The Ollama container has not been started."],
    ["Ollama kontejner: {}", "Ollama container: {}"],
    ["HTTP klient ni na voljo.", "The HTTP client is not available."],
    ["Povezava z Ollama ({}) ni uspela: {}", "Connecting to Ollama ({}) failed: {}"],
    ["Ollama na {} je vrnil HTTP {}", "Ollama at {} returned HTTP {}"],
    ["Ollama na {} ni dosegljiv: {}", "Ollama at {} cannot be reached: {}"],
    ["Začenjam prenos (pulling manifest)...", "Starting the download (pulling manifest)..."],
  ].map(([sl, en]) => [new RegExp(`^${sl.split("{}").map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("(.*?)")}$`), en]);

  function serverText(value) {
    const text = String(value == null ? "" : value);
    if (state.lang !== "en" || !text) return text;
    // Several warnings or steps may arrive joined into one line.
    for (const [pattern, en] of SERVER_TEXT) {
      const found = pattern.exec(text);
      if (found) { let i = 1; return en.replace(/\{\}/g, () => found[i++]); }
    }
    return text.includes(" · ") ? text.split(" · ").map(serverText).join(" · ") : text;
  }

  function esc(str) {
    return String(str == null ? "" : str)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function fmtNum(n) { return Number(n || 0).toLocaleString(state.lang === "sl" ? "sl-SI" : "en-US"); }

  // Safe Markdown renderer for Claude-Code style chat (always escapes HTML first!)
  function renderMarkdown(raw) {
    const text = String(raw || "");
    const parts = text.split(/```([a-zA-Z0-9_-]*)\n?([\s\S]*?)```/g);
    let html = "";
    for (let i = 0; i < parts.length; i += 3) {
      let seg = esc(parts[i] || "");
      seg = seg.replace(/`([^`\n]+)`/g, '<code class="md-inline">$1</code>');
      seg = seg.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
      seg = seg.replace(/^### (.+)$/gm, '<div style="font-weight:700;margin:6px 0 2px">$1</div>');
      seg = seg.replace(/^- (.+)$/gm, '<div style="padding-left:10px">• $1</div>');
      seg = seg.replace(/<\/div>\n/g, "</div>").replace(/\n/g, "<br>");
      html += seg;
      if (i + 2 < parts.length) {
        const lang = esc(parts[i + 1] || "code");
        const codeRaw = parts[i + 2] || "";
        const codeEsc = esc(codeRaw);
        html += `<div class="md-code-wrap"><div class="md-code-head"><span>${lang}</span><button class="copy-mini" data-copy-text="${esc(codeRaw)}" type="button">${esc(tr("lzCopy"))}</button></div><pre><code>${codeEsc}</code></pre></div>`;
      }
    }
    return html;
  }

  function renderChatMessage(m, fallbackBotName, hasReplyAfter = false) {
    const timeStr = m.time || "";
    if (m.role === "user") {
      const answered = Boolean(hasReplyAfter);
      return `
        <div class="msg-user rise">
          <div class="bubble">
            ${String(m.text).includes(BUILD_MARK) ? `<span class="chip t-info">${esc(tr("buildChip"))}</span>` : ""}
            ${String(m.text).includes(DESIGN_MARK) ? `<span class="chip t-info">${esc(tr("designMode"))}</span>` : ""}
            <div>${renderMarkdown(withoutBrief(m.text))}</div>
            ${withoutBrief(m.text) === String(m.text || "").trim() ? "" : foldedText("fullMessage", String(m.text))}
            <div class="msg-meta">
              <span>${esc(timeStr)}</span>
              <span class="read-mark ${answered ? "read" : ""}" title="${answered ? tr("chatAnswered") : m.failed ? tr("chatTaskFailed") : tr("chatSentToAgent")}">${answered ? tr("chatMarkAnswered") : m.failed ? tr("chatMarkFailed") : tr("chatMarkSent")}</span>
            </div>
          </div>
        </div>
      `;
    }
    const who = m.who || fallbackBotName || "Agent";
    // Reasoning models return their scratchpad inline; keep it out of the answer and the copy button.
    const think = String(m.text || "").match(/^\s*<think>([\s\S]*?)<\/think>\s*/);
    const answer = think ? m.text.slice(think[0].length) : m.text;
    const thought = think && think[1].trim() ? `<details class="chat-trace-details"><summary>${esc(tr("chatThinking"))}</summary><pre class="chat-thinking-pre" style="margin-top:6px">${esc(think[1].trim())}</pre></details>` : "";
    return `
      <div class="msg-bot rise">
        <span class="avatar" style="background:#E6ECFD;color:#2745B8">${esc(who.slice(0, 1).toUpperCase())}</span>
        <div class="bubble">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;font-size:12px;margin-bottom:4px">
            <b>${esc(who)}</b>
            <button class="btn ghost sm" data-copy-text="${esc(answer)}" type="button" style="min-height:24px;padding:0 6px;font-size:11px">${esc(tr("lzCopy"))}</button>
          </div>
          ${thought}
          <div>${renderMarkdown(answer)}</div>
          <div class="msg-meta">
            <span>${esc(timeStr)}</span>
            <span class="read-mark read">✓✓ Dostavljeno</span>
          </div>
        </div>
      </div>
    `;
  }

  // The sample code is built per call so its texts follow the chosen language.
  const reactStarterTemplate = () => { const q = (key) => JSON.stringify(tr(key)).replace(/</g, "\\u003c"); return `function App({ data }) {
  const [tab, setTab] = React.useState("overview");
  const e = React.createElement;
  return e("div", { style: { fontFamily: "Inter, system-ui, sans-serif", padding: "16px", color: "#1C2024" } },
    e("div", { style: { display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "14px" } },
      e("div", null,
        e("h2", { style: { margin: 0, fontSize: "18px" } }, data.agent.name + " · Custom React Dashboard"),
        e("div", { style: { fontSize: "12px", color: "#5B6472" } }, data.agent.model + " · " + data.orgName)
      ),
      e("div", { style: { display: "flex", gap: "6px" } },
        e("button", { onClick: () => setTab("overview"), style: { padding: "6px 12px", borderRadius: "8px", border: "1px solid #D5D9E1", background: tab === "overview" ? "#3D63DD" : "#fff", color: tab === "overview" ? "#fff" : "#1C2024", cursor: "pointer" } }, ${q("rtMetrics")}),
        e("button", { onClick: () => setTab("tasks"), style: { padding: "6px 12px", borderRadius: "8px", border: "1px solid #D5D9E1", background: tab === "tasks" ? "#3D63DD" : "#fff", color: tab === "tasks" ? "#fff" : "#1C2024", cursor: "pointer" } }, ${q("rtTasks")} + data.tasks.length + ")")
      )
    ),
    tab === "overview"
      ? e("div", { style: { display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: "10px" } },
          e("div", { style: { padding: "12px", borderRadius: "12px", border: "1px solid #E3E5EA", background: "#F9FAFF" } },
            e("div", { style: { fontSize: "11px", color: "#5B6472", textTransform: "uppercase" } }, "TPM"),
            e("div", { style: { fontSize: "24px", fontWeight: 700, color: "#3D63DD" } }, data.tpm)
          ),
          e("div", { style: { padding: "12px", borderRadius: "12px", border: "1px solid #E3E5EA", background: "#F3FBF7" } },
            e("div", { style: { fontSize: "11px", color: "#5B6472", textTransform: "uppercase" } }, ${q("rtSpeed")}),
            e("div", { style: { fontSize: "24px", fontWeight: 700, color: "#14633B" } }, data.tps + " tok/s")
          ),
          e("div", { style: { padding: "12px", borderRadius: "12px", border: "1px solid #E3E5EA", background: "#FFFBF5" } },
            e("div", { style: { fontSize: "11px", color: "#5B6472", textTransform: "uppercase" } }, ${q("rtTokens5h")}),
            e("div", { style: { fontSize: "24px", fontWeight: 700, color: "#8F4300" } }, data.usage5h)
          )
        )
      : e("div", { style: { display: "flex", flexDirection: "column", gap: "8px" } },
          data.tasks.length
            ? data.tasks.slice(0, 8).map((t) =>
                e("div", { key: t.id, style: { padding: "10px 12px", borderRadius: "10px", border: "1px solid #E3E5EA", display: "flex", justifyContent: "space-between" } },
                  e("span", { style: { fontWeight: 600 } }, t.title),
                  e("span", { style: { fontSize: "12px", color: "#3D63DD" } }, t.state)
                )
              )
            : e("div", { style: { color: "#5B6472", fontSize: "13px" } }, ${q("rtNoTasks")})
        )
  );
}`; };

  // Dashboard code runs in a separate frame with its own policy: no access to this page and no
  // web requests. The frame asks for its document once it has loaded.
  function dashboardFrameHtml(doc, title, style = "") {
    return `<iframe class="dash-frame" style="${style}" sandbox="allow-scripts" src="/v1/ui/dashboard-frame" data-dashboard-doc="${esc(doc)}" title="${esc(title)}"></iframe>`;
  }
  function dashboardMessage(event) {
    if (event.data !== "botbook-dashboard-ready") return;
    const frame = Array.from(document.querySelectorAll("iframe[data-dashboard-doc]")).find((f) => f.contentWindow === event.source);
    if (frame) frame.contentWindow.postMessage({ dashboard: frame.getAttribute("data-dashboard-doc") }, "*");
  }

  function buildSandboxedReactHtml(userCode, payload) {
    const safeJson = JSON.stringify(payload).replace(/</g, "\\u003c");
    const safeCode = String(userCode || reactStarterTemplate()).replace(/<\/script/gi, "<\\/script");
    return `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;background:#fff;font-family:Inter,system-ui,sans-serif}</style></head><body><div id="root"></div><script>
const __states = []; let __idx = 0; let __rootFn = null;
const React = {
  createElement(tag, props, ...children) {
    if (typeof tag === "function") return tag(Object.assign({}, props, { children }));
    const el = document.createElement(tag);
    if (props) {
      for (const [k, v] of Object.entries(props)) {
        if (k === "style" && typeof v === "object") Object.assign(el.style, v);
        else if (k.startsWith("on") && typeof v === "function") el.addEventListener(k.slice(2).toLowerCase(), v);
        else if (k === "className") el.className = v;
        else if (k !== "key" && k !== "children" && v != null) el.setAttribute(k, String(v));
      }
    }
    const add = (c) => {
      if (Array.isArray(c)) c.forEach(add);
      else if (c instanceof Node) el.appendChild(c);
      else if (c != null && c !== false) el.appendChild(document.createTextNode(String(c)));
    };
    children.forEach(add);
    return el;
  },
  useState(init) {
    const i = __idx++;
    if (!(i in __states)) __states[i] = typeof init === "function" ? init() : init;
    return [__states[i], (val) => { __states[i] = typeof val === "function" ? val(__states[i]) : val; __render(); }];
  }
};
const DATA = ${safeJson};
function __render() {
  __idx = 0;
  const root = document.getElementById("root");
  root.innerHTML = "";
  try {
    const node = __rootFn({ data: DATA });
    if (node instanceof Node) root.appendChild(node);
  } catch (err) {
    root.textContent = ${JSON.stringify(tr("dbReactError")).replace(/</g, "\\u003c")} + err.message;
  }
}
try {
  ${safeCode}
  __rootFn = typeof App === "function" ? App : () => React.createElement("div", { style: { padding: "16px" } }, ${JSON.stringify(tr("dbDefineApp")).replace(/</g, "\\u003c")});
  __render();
} catch (err) {
  document.getElementById("root").textContent = ${JSON.stringify(tr("dbSyntaxError")).replace(/</g, "\\u003c")} + err.message;
}
</script></body></html>`;
  }

  function svgIcon(name, size = 20) {
    const d = ICONS[name] || ICONS.bolt;
    return `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`;
  }

  function showToast(msg, tone) {
    const el = document.getElementById("toast");
    if (!el) return;
    const text = String(msg || "");
    const resolvedTone = tone || (/^(napaka|error|http\s+\d|failed|invalid|unauthorized|forbidden)/i.test(text) ? "bad" : "info");
    const icon = resolvedTone === "ok" ? "✓" : resolvedTone === "bad" ? "✕" : "ℹ";
    el.className = `toast ${resolvedTone}`;
    el.innerHTML = `<span style="font-weight:800">${icon}</span><span>${esc(text)}</span>`;
    el.hidden = false;
    clearTimeout(showToast._t);
    showToast._t = setTimeout(() => { el.hidden = true; }, resolvedTone === "bad" ? 4500 : 3200);
  }

  function setButtonBusy(btn, busyText) {
    if (!btn) return () => {};
    const prevHtml = btn.innerHTML;
    const prevDisabled = btn.disabled;
    btn.disabled = true;
    btn.classList.add("loading");
    btn.innerHTML = `<span class="spinner sm-spin"></span><span>${esc(busyText)}</span>`;
    return () => {
      btn.disabled = prevDisabled;
      btn.classList.remove("loading");
      btn.innerHTML = prevHtml;
    };
  }

  // One create per form at a time. An unchanged body keeps its Idempotency-Key until the whole step succeeds,
  // so a retry after a lost reply cannot create a second item.
  const busyForms = new Set(), formKeys = {};
  async function createOnce(form, body, create) {
    const name = form.id;
    if (busyForms.has(name)) return false;
    const signature = JSON.stringify(body);
    if (!formKeys[name] || formKeys[name].signature !== signature) {
      formKeys[name] = { signature, key: `ui-${name}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}` };
    }
    const button = form.querySelector && form.querySelector('[type="submit"]');
    busyForms.add(name);
    if (button) button.disabled = true;
    try {
      await create(formKeys[name].key);
      delete formKeys[name];
      return true;
    } finally {
      busyForms.delete(name);
      if (button) button.disabled = false;
    }
  }

  function getModelChoicesForProfile(profile) {
    const kind = profile ? profile.kind : "";
    const choices = [];
    if (kind === "claude_cli") {
      choices.push(
        { value: "", label: tr("mcClaudeDefault") },
        { value: "sonnet", label: tr("mcSonnet") },
        { value: "opus", label: tr("mcOpus") },
        { value: "haiku", label: tr("mcHaiku") },
        ...CODE_MODELS.map(([value, label]) => ({ value, label: `Claude ${label} (${value})` }))
      );
    } else if (kind === "codex_cli") {
      choices.push(
        { value: "", label: tr("mcCodexDefault") },
        { value: "gpt-5.3-codex", label: tr("mcGpt53") },
        { value: "gpt-5.2", label: tr("mcGpt52") },
        { value: "o4-mini", label: tr("mcO4") }
      );
    } else if (kind === "antigravity_cli") {
      choices.push(
        { value: "", label: tr("mcAgDefault") },
        { value: "gemini-2.5-pro", label: tr("mcGemPro") },
        { value: "gemini-2.5-flash", label: tr("mcGemFlash") }
      );
    } else {
      const defLabel = profile && profile.model ? tr("mcProfileDefault", { model: profile.model }) : tr("mcProfileDefaultBare");
      choices.push({ value: "", label: defLabel });
      const seen = new Set([""]);
      const addOpt = (val, lbl) => {
        if (!val || seen.has(val)) return;
        seen.add(val);
        choices.push({ value: val, label: lbl });
      };
      for (const pr of (state.presets || [])) {
        const tag = pr.ollama_tag || pr.model;
        addOpt(tag, `${pr.display_name} (${tag})`);
      }
      const lmModels = (state.localModelsStatus && Array.isArray(state.localModelsStatus.models)) ? state.localModelsStatus.models : [];
      for (const m of lmModels) {
        if (m.installed) addOpt(m.ollama_tag || m.model, tr("mcInstalled", { name: m.display_name }));
      }
      const pulls = (state.ollamaRuntime && Array.isArray(state.ollamaRuntime.pulls)) ? state.ollamaRuntime.pulls : [];
      for (const p of pulls) {
        if (p.model_tag && !p.error) addOpt(p.model_tag, tr("mcLocalOllama", { tag: p.model_tag }));
      }
    }
    choices.push({ value: "__custom__", label: tr("rmCustomModel") });
    return choices;
  }

  function renderModelPickerHtml(prefix, profileId, currentModel) {
    const prof = state.profiles.find((p) => p.id === profileId) || state.profiles[0] || null;
    const choices = getModelChoicesForProfile(prof);
    const cur = (currentModel || "").trim();
    const isKnown = choices.some((c) => c.value === cur);
    const selVal = cur && !isKnown ? "__custom__" : cur;
    return `
      <select id="${prefix}-model-sel" data-model-select="${prefix}" class="input">
        ${choices.map((c) => `<option value="${esc(c.value)}" ${selVal === c.value ? "selected" : ""}>${esc(c.label)}</option>`).join("")}
      </select>
      <input id="${prefix}-model-custom" class="input mono" placeholder="${esc(tr("lzModelHint"))}" value="${esc(cur && !isKnown ? cur : "")}" style="margin-top:6px;${selVal === "__custom__" ? "" : "display:none"}">
    `;
  }

  function readModelPickerValue(prefix) {
    const sel = document.getElementById(`${prefix}-model-sel`);
    if (!sel) return "";
    if (sel.value === "__custom__") {
      const cust = document.getElementById(`${prefix}-model-custom`);
      return cust ? cust.value.trim() : "";
    }
    return sel.value.trim();
  }

  function stopChatThinking() {
    state.chatThinking = null;
    if (state.followTimer) {
      clearInterval(state.followTimer);
      state.followTimer = null;
    }
    if (state.chatThinkingTimer) {
      clearInterval(state.chatThinkingTimer);
      state.chatThinkingTimer = null;
    }
  }

  function startChatThinking(agent, sessionId, taskId) {
    stopChatThinking();
    state.followTimer = setInterval(followActivity, 600);
    const prevBotCount = state.chatMessages.filter((m) => m.role !== "user").length;
    state.chatThinking = { startedAt: Date.now(), agentId: agent.id, agentName: agent.name || "Agent", sessionId, prevBotCount, taskId };
    state.chatThinkingTimer = setInterval(() => {
      const el = document.getElementById("chat-thinking-elapsed");
      if (el && state.chatThinking) {
        const secs = Math.max(1, Math.floor((Date.now() - state.chatThinking.startedAt) / 1000));
        el.textContent = `${secs}s`;
      } else if (!state.chatThinking) {
        stopChatThinking();
      }
    }, 1000);
  }

  function fmtDriverKind(kind) {
    if (kind === "claude_cli") return { label: "Claude Code", cls: "prov-claude", short: "Claude" };
    if (kind === "codex_cli") return { label: "OpenAI Codex", cls: "prov-codex", short: "Codex" };
    if (kind === "antigravity_cli") return { label: "Google Antigravity", cls: "prov-google", short: "Antigravity" };
    if (kind === "openai_endpoint") return { label: tr("lxLocalOllama"), cls: "prov-local", short: "Ollama" };
    return { label: kind || tr("lzProfile"), cls: "t-mute", short: kind || "AI" };
  }

  function fmtProfileStatus(status) {
    const s = String(status || "").toLowerCase();
    if (s === "ready" || s === "active") return { label: tr("stReady"), tone: "t-ok", ready: true };
    if (s === "login_required" || s === "provider_login_required") return { label: tr("stLoginNeeded"), tone: "t-warn", ready: false };
    if (s === "subscription_required") return { label: tr("stSubNeeded"), tone: "t-warn", ready: false };
    if (s === "endpoint_not_configured" || s === "unconfigured") return { label: tr("stNotSet"), tone: "t-warn", ready: false };
    if (s === "endpoint_disabled" || s === "disabled") return { label: tr("stDisabled"), tone: "t-mute", ready: false };
    if (s === "sandbox_unavailable") return { label: tr("stNoSandbox"), tone: "t-bad", ready: false };
    if (s === "runtime_check_required") return { label: tr("stCheckState"), tone: "t-info", ready: false };
    return { label: status || tr("worldUnknown"), tone: "t-mute", ready: false };
  }

  function fmtTaskState(st) {
    if (st === "waiting_question") return { label: tr("waitingQuestion"), tone: "t-warn" };
    if (st === "waiting_bus") return { label: tr("waitingBus"), tone: "t-info" };
    if (st === "completed") return { label: tr("done"), tone: "t-ok" };
    if (st === "running") return { label: tr("running"), tone: "t-info" };
    if (st === "queued") return { label: tr("stQueued"), tone: "t-info" };
    if (st === "awaiting_approval") return { label: tr("awaiting"), tone: "t-warn" };
    if (st === "failed" || st === "rejected") return { label: st === "failed" ? tr("stError") : tr("stRejected"), tone: "t-bad" };
    return { label: st || "—", tone: "t-mute" };
  }

  function currentChatAgentId() {
    const selected = state.view === "chat" ? state.selectedSessionAgentId : state.mainChatAgentId;
    return (state.agents.find((a) => a.id === selected) || state.agents[0] || {}).id || null;
  }

  function reconcileChatSession() {
    if (state.view !== "chat" && state.view !== "main_chat") return false;
    const agentId = currentChatAgentId();
    const current = state.sessions.find((s) => s.id === state.activeSessionId);
    if (current && current.agent_id === agentId) return false;
    const next = state.sessions.find((s) => s.agent_id === agentId);
    const nextId = next ? next.id : null;
    if (state.activeSessionId === nextId && state.messagesSessionId === nextId) return false;
    state.activeSessionId = nextId;
    state.chatMessages = [];
    state.messagesSessionId = null;
    stopChatThinking();
    return true;
  }

  // Every message is a new task unless the person chose to continue the open session.
  const sessionLabel = (s) => `#${s.number || "?"} ${s.title}`;
  function reusableSession(agentId) {
    const open = state.sessions.find((s) => s.id === state.activeSessionId && s.agent_id === agentId);
    if (!open) return null;
    const empty = state.messagesSessionId === open.id && !state.chatMessages.length;
    return empty || state.continueSession === open.id ? open : null;
  }
  const sessionTitle = (text) => {
    const line = String(text).replace(/\s+/g, " ").trim();
    // Cut by code point: half of a surrogate pair is not valid text for the server.
    const chars = [...line];
    return chars.length > 60 ? `${chars.slice(0, 59).join("")}…` : line;
  };
  function chatModeHtml(agentId) {
    const open = state.sessions.find((s) => s.id === state.activeSessionId && s.agent_id === agentId);
    const going = Boolean(open && state.continueSession === open.id);
    const choice = (value, label, on) => `<button class="mode-btn" type="button" data-chat-mode="${value}" aria-pressed="${on}" ${value === "continue" && !open ? "disabled" : ""}>${esc(label)}</button>`;
    return `<div class="chat-mode" role="group" aria-label="${esc(tr("sessionPick"))}">
      ${choice("new", tr("newTaskMode"), !going)}${choice("continue", tr("continueMode"), going)}
      <button class="mode-btn" type="button" data-build-mode aria-pressed="${Boolean(state.buildMode)}">${esc(tr("buildMode"))}</button>
      <button class="mode-btn" type="button" data-design-mode aria-pressed="${Boolean(state.designMode)}">${esc(tr("designMode"))}</button>
      <span class="muted small">${esc(tr(state.designMode ? "designHint" : state.buildMode ? "buildHint" : going ? "continueHint" : "newTaskHint"))}</span>
    </div>`;
  }

  function chatDraftKey() {
    return `${currentChatAgentId() || ""}:${state.activeSessionId || "new"}`;
  }

  async function loadActiveSessionMessages(shouldRender = true) {
    const token = state.token, org = state.orgId, sessionId = state.activeSessionId;
    const generation = ++messageGeneration;
    if (!token || !org) return;
    const msgs = sessionId ? await safeGet(`/v1/orgs/${org}/sessions/${sessionId}/messages`, []) : [];
    if (token !== state.token || org !== state.orgId || sessionId !== state.activeSessionId || generation !== messageGeneration) return;
    state.chatMessages = Array.isArray(msgs) ? msgs.map((m) => ({
      role: m.role === "user" ? "user" : "assistant",
      taskId: m.task_id, text: m.content, setupBuilder: m.setup_builder === true
    })) : [];
    state.messagesSessionId = sessionId;
    if (shouldRender) render();
  }

  function fmtDurationMs(ms) {
    const n = Number(ms || 0);
    if (!n || n < 0) return "0.1s";
    if (n < 1000) return `${Math.max(100, Math.round(n))}ms`;
    const secs = n / 1000;
    if (secs < 60) return `${secs.toFixed(1)}s`;
    const mins = Math.floor(secs / 60);
    const rem = Math.round(secs % 60);
    return `${mins}m ${rem}s`;
  }

  function renderActivityChips(act) {
    if (!act) return "";
    const tools = Array.isArray(act.tools) ? act.tools : [];
    const files = Array.isArray(act.files) ? act.files : [];
    if (!tools.length && !files.length) return "";
    return `
      <div class="chat-activity-chips">
        ${tools.map((t) => `<span class="chat-chip-tool">${esc(t)}</span>`).join("")}
        ${files.map((f) => `<span class="chat-chip-file" title="${esc(f)}">${esc(f)}</span>`).join("")}
      </div>
    `;
  }

  // The answer is revealed gradually, so it reads as typing even when it arrives in pieces.
  const typing = { task: null, shown: 0, target: "", frame: 0 };
  const calm = () => state.noAnim || Boolean(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  function typedAnswer(act) {
    const answer = String((act && act.answer) || "");
    if (typing.task !== act.task_id) Object.assign(typing, { task: act.task_id, shown: 0 });
    typing.target = answer;
    if (calm()) typing.shown = answer.length;
    return answer.slice(0, typing.shown);
  }
  // Faster when it has fallen far behind, never slower than two characters a frame.
  const typingStep = (shown, length) => Math.min(length, shown + Math.max(2, Math.ceil((length - shown) / 24)));
  function typeFrame() {
    typing.frame = 0;
    const box = document.getElementById("live-answer");
    if (!box || typing.shown >= typing.target.length) return;
    typing.shown = typingStep(typing.shown, typing.target.length);
    box.textContent = typing.target.slice(0, typing.shown);
    const scroll = document.getElementById("chat-scroll");
    if (scroll && scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < 120) scroll.scrollTop = scroll.scrollHeight;
    scheduleTyping();
  }
  function scheduleTyping() {
    if (!typing.frame && window.requestAnimationFrame) typing.frame = window.requestAnimationFrame(typeFrame);
  }

  function liveActivityHtml(act) {
    const steps = Array.isArray(act.steps) ? act.steps : [];
    const answer = typedAnswer(act);
    const part = (title, body) => `<div class="live-part"><span class="eyebrow">${esc(title)}</span>${body}</div>`;
    return `${renderActivityChips(act)}
      ${steps.length > 1 ? part(tr("liveSteps"), `<ol class="live-steps">${steps.map((s) => `<li>${esc(serverText(s))}</li>`).join("")}</ol>`) : ""}
      ${act.thinking ? part(`${tr("liveThinking")} · ${fmtNum(String(act.thinking).length)} ${tr("liveChars")}`, `<pre class="chat-thinking-pre" data-follow>${esc(act.thinking)}</pre>`) : ""}
      ${act.answer ? part(tr("liveAnswer"), `<div id="live-answer" class="live-answer">${esc(answer)}</div>`) : ""}`;
  }

  // While an agent works, only its box is refreshed, several times a second.
  async function followActivity() {
    const agentId = currentChatAgentId();
    const box = document.getElementById("chat-live");
    if (!box || !agentId || state.following) return;
    state.following = true;
    try {
      const data = await safeGet(`/v1/orgs/${state.orgId}/agents/efforts`, null);
      const act = data && data.activity && data.activity[agentId];
      if (!act || act.state !== "working") return;
      state.agentActivity = data.activity;
      const current = document.getElementById("chat-live");
      if (!current) return;
      current.innerHTML = liveActivityHtml(act);
      current.querySelectorAll("[data-follow]").forEach((el) => { el.scrollTop = el.scrollHeight; });
      const phase = document.getElementById("chat-live-phase");
      if (phase && act.phase) phase.textContent = serverText(act.phase);
      scheduleTyping();
    } finally { state.following = false; }
  }

  // A card built from agent output must never stop the rest of the chat from being drawn.
  function safeCard(build, message, invalid) {
    try { return build(message); } catch (_) { return `<div class="plan-card" role="alert"><b>${esc(tr(invalid))}</b></div>`; }
  }

  function renderChatFeedMessages(fallbackName, agent) {
    const msgs = state.chatMessages || [];
    const act = agent && state.agentActivity ? state.agentActivity[agent.id] : null;
    let lastAssistantIdx = -1;
    for (let i = msgs.length - 1; i >= 0; i--) {
      if (msgs[i].role !== "user") {
        lastAssistantIdx = i;
        break;
      }
    }
    let html = "";
    const taskById = new Map((state.tasks || []).map((t) => [t.id, t]));
    for (let i = 0; i < msgs.length; i++) {
      const task = taskById.get(msgs[i].taskId);
      const hasReplyAfter = msgs[i].role === "user" && msgs.slice(i + 1).some((x) => x.role !== "user" && x.taskId === msgs[i].taskId);
      const design = msgs[i].role !== "user" && askedFor(msgs[i], DESIGN_MARK) ? safeCard(designCardHtml, msgs[i], "designInvalid") : "";
      const card = design || (msgs[i].role !== "user" ? safeCard(planCardHtml, msgs[i], "planInvalid") : "");
      html += renderChatMessage({
        ...msgs[i],
        // The card shows a readable plan, so its raw block is left out of the bubble.
        text: card && !card.includes('role="alert"') ? String(msgs[i].text).replace(design ? DESIGN_BLOCK : /```botbook-plan[\s\S]*?```/, "").trim() : msgs[i].text,
        time: msgs[i].role === "user" && task ? task.updated : "",
        failed: Boolean(task && task.state === "failed")
      }, fallbackName, hasReplyAfter) + card;
      if (i === lastAssistantIdx && act && act.state === "done" && act.task_id === msgs[i].taskId) {
        // An inline <think> block is already shown inside the answer.
        const hasThinking = Boolean(act.thinking && String(act.thinking).trim() && !msgs[i].text.includes("<think>"));
        const hasToolsOrFiles = (Array.isArray(act.tools) && act.tools.length > 0) || (Array.isArray(act.files) && act.files.length > 0);
        const durLabel = act.duration_ms ? fmtDurationMs(act.duration_ms) : null;
        const steps = Array.isArray(act.steps) ? act.steps : [];
        if (durLabel || hasThinking || hasToolsOrFiles || steps.length > 1) {
          html += `
            <div class="chat-trace-strip">
              <div class="chat-trace-meta">
                ${durLabel ? `<span class="chat-duration-pill">⏱ ${esc(durLabel)}</span>` : ""}
                ${renderActivityChips(act)}
              </div>
              ${hasThinking || steps.length > 1 ? `
                <details class="chat-trace-details">
                  <summary>${esc(tr("showProcess"))}</summary>
                  ${steps.length > 1 ? `<ol class="live-steps">${steps.map((s) => `<li>${esc(serverText(s))}</li>`).join("")}</ol>` : ""}
                  ${hasThinking ? `<pre class="chat-thinking-pre" style="margin-top:6px">${esc(act.thinking)}</pre>` : ""}
                </details>
              ` : ""}
            </div>
          `;
        }
      }
    }
    const lastMsg = msgs.length ? msgs[msgs.length - 1] : null;
    const waitingForReply = Boolean(lastMsg && lastMsg.role === "user");
    const agentTasks = agent ? (state.tasks || []).filter((t) => t.agentId === agent.id) : [];
    const latestTask = lastMsg && lastMsg.taskId ? taskById.get(lastMsg.taskId) || null : agentTasks[0] || null;
    const liveWorking = Boolean(act && act.state === "working");
    const held = Boolean(latestTask && (waitingForReply || (lastMsg && lastMsg.taskId === latestTask.id)) && ["waiting_question", "waiting_bus"].includes(latestTask.state));
    const settled = held || Boolean(waitingForReply && latestTask && ["failed", "rejected", "awaiting_approval"].includes(latestTask.state));
    const pendingHere = Boolean(state.chatThinking && state.chatThinking.sessionId === state.activeSessionId && !settled);

    if (pendingHere || (waitingForReply && latestTask && (latestTask.state === "running" || latestTask.state === "queued")) || (waitingForReply && liveWorking)) {
      const startedAt = (liveWorking && act.started_at_ms)
        ? act.started_at_ms
        : (state.chatThinking && state.chatThinking.startedAt) || Date.now();
      const secs = Math.max(1, Math.floor((Date.now() - startedAt) / 1000));
      const who = (state.chatThinking && state.chatThinking.agentName) || fallbackName || "Agent";
      const phaseText = (liveWorking && act.phase)
        ? serverText(act.phase)
        : (latestTask && latestTask.state === "queued" ? tr("chatQueued") : tr("chatThinkingAnswer"));
      html += `
        <div class="msg-bot rise">
          <span class="avatar" style="background:#E8EEFF;color:#243EA8">${esc(who.slice(0, 1))}</span>
          <div class="chat-activity-box">
            <div class="chat-activity-head">
              <div style="display:flex;align-items:center;gap:8px">
                <span class="dots"><i></i><i></i><i></i></span>
                <span><b>${esc(who)}</b> · <span id="chat-live-phase">${esc(phaseText)}</span></span>
              </div>
              <span id="chat-thinking-elapsed" class="chat-duration-pill">⏱ ${secs}s</span>
            </div>
            <div id="chat-live">${liveWorking ? liveActivityHtml(act) : ""}</div>
          </div>
        </div>
      `;
    } else if (held) {
      const target = latestTask.state === "waiting_question" ? "rooms" : "tasks";
      html += `
        <div class="card rise" role="status" style="padding:14px 16px;display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap">
          <b style="font-size:13px">${esc(fmtTaskState(latestTask.state).label)}</b>
          <button class="btn sm" data-nav="${target}" type="button">${esc(tr(target))}</button>
        </div>
      `;
    } else if (waitingForReply && latestTask && latestTask.state === "awaiting_approval") {
      html += `
        <div class="card rise" style="padding:14px 16px;background:var(--warn-bg);border-color:rgba(217,119,6,.3);display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap">
          <div style="font-size:13px;color:var(--warn-ink)">${tr("chatNeedsApproval")}</div>
          <button class="btn primary sm" data-approve-task="${esc(latestTask.id)}" type="button">${esc(tr("chatApproveNow"))}</button>
        </div>
      `;
    } else if (waitingForReply && latestTask && latestTask.state === "failed") {
      const errCode = String(latestTask.error || "driver_unavailable");
      const actHint = act && act.state === "error" && act.task_id === latestTask.id && act.error_hint ? serverText(act.error_hint) : "";
      const hint = actHint
        ? actHint
        : errCode.includes("interrupted_repeatedly")
          ? tr("chatErrInterrupted")
          : errCode.includes("driver_unavailable")
          ? tr("chatErrDriver")
          : errCode.includes("quota")
            ? tr("chatErrQuota")
            : errCode.includes("sandbox")
              ? tr("chatErrSandbox")
              : tr("errReason", { reason: serverText(errCode) });
      const durBadge = act && act.duration_ms ? `<span class="chat-duration-pill">⏱ ${esc(fmtDurationMs(act.duration_ms))}</span>` : "";
      html += `
        <div class="card rise" style="padding:14px 16px;background:var(--bad-bg);border-color:rgba(220,38,38,.28);display:flex;flex-direction:column;gap:8px">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap">
            <div style="font-size:13.5px;font-weight:700;color:var(--bad-ink)">${esc(tr("chatAgentFailed", { code: errCode }))}</div>
            ${durBadge}
          </div>
          <div class="small" style="color:var(--bad-ink)">${esc(hint)}</div>
          <div style="display:flex;gap:8px;flex-wrap:wrap">
            <button class="btn sm" data-nav="profiles" type="button">${esc(tr("chatOpenProfiles"))}</button>
            <button class="btn sm" data-nav="tasks" type="button">${esc(tr("chatOpenTasks"))}</button>
          </div>
        </div>
      `;
    }
    return html;
  }

  function renderThinkingBubble(fallbackName) {
    if (!state.chatThinking) return "";
    const secs = Math.max(1, Math.floor((Date.now() - state.chatThinking.startedAt) / 1000));
    const who = state.chatThinking.agentName || fallbackName || "Agent";
    return `
      <div class="msg-bot rise">
        <span class="avatar" style="background:#E8EEFF;color:#243EA8">${esc(who.slice(0, 1))}</span>
        <div class="thinking-bubble">
          <span class="dots"><i></i><i></i><i></i></span>
          <span>${esc(tr("chatWhoThinking", { who }))}</span>
          <span id="chat-thinking-elapsed" class="thinking-timer">${secs}s</span>
        </div>
      </div>
    `;
  }

  // One point per minute for the last 12 minutes, from the attempt times rather than from page refreshes.
  function tokensPerMinute(attempts, nowSec) {
    const series = Array(12).fill(0);
    for (const a of attempts) {
      const age = Math.max(0, Math.floor((nowSec - (a.finished_at || a.started_at || nowSec)) / 60));
      if (a.tokens && age < 12) series[11 - age] += Number(a.tokens.input || 0) + Number(a.tokens.output || 0);
    }
    return series;
  }

  function computeMetrics() {
    const now = Math.floor(Date.now() / 1000);
    let recentTokens = 0, tokens5h = 0, tokens7d = 0, totalInput = 0, totalCached = 0, totalOutput = 0, tpsSum = 0, tpsCount = 0;
    for (const a of state.attempts) {
      if (!a.tokens) continue;
      const inp = Number(a.tokens.input || 0);
      const cac = Number(a.tokens.cached_input || 0);
      const out = Number(a.tokens.output || 0);
      const sum = inp + out;
      totalInput += inp;
      totalCached += cac;
      totalOutput += out;
      const ts = a.finished_at || a.started_at || now;
      if (now - ts <= 300) recentTokens += sum;
      if (now - ts <= 5 * 3600) tokens5h += sum;
      if (now - ts <= 7 * 86400) tokens7d += sum;
      if (a.finished_at && a.started_at && a.finished_at > a.started_at && out > 0) {
        tpsSum += out / Math.max(1, a.finished_at - a.started_at);
        tpsCount += 1;
      }
    }
    const tpm = Math.round(recentTokens / 5);
    const avgTps = tpsCount > 0 ? Math.round(tpsSum / tpsCount) : 0;
    const cachePct = totalInput > 0 ? Math.round((totalCached / totalInput) * 100) : 0;
    if (state.orgBudgetUsage && state.orgBudgetUsage.observed_tokens) {
      tokens7d = Math.max(tokens7d, Number(state.orgBudgetUsage.observed_tokens));
    }
    const orgWeeklyLimit = state.orgBudget && state.orgBudget.limit_tokens != null ? Number(state.orgBudget.limit_tokens) : null;
    const providers = {};
    for (const [k, cfg] of Object.entries(state.providerLimits)) {
      let p5h = 0, p7d = 0, reportedQuota = null;
      for (const a of state.attempts) {
        if (a.driver_kind !== k) continue;
        if (typeof a.quota_percent === "number") reportedQuota = a.quota_percent;
        if (!a.tokens) continue;
        const s = Number(a.tokens.input || 0) + Number(a.tokens.output || 0);
        const ts = a.finished_at || a.started_at || now;
        if (now - ts <= 5 * 3600) p5h += s;
        if (now - ts <= 7 * 86400) p7d += s;
      }
      providers[k] = {
        key: k,
        label: cfg.label,
        h5: p5h,
        d7: p7d,
        pct5h: reportedQuota,
        pct7d: orgWeeklyLimit ? Math.min(100, Math.round((p7d / orgWeeklyLimit) * 100)) : null,
        reportedQuota
      };
    }
    return { tpm, avgTps, tokens5h, tokens7d, orgWeeklyLimit, totalInput, totalCached, totalOutput, total: totalInput + totalOutput, cachePct, providers };
  }

  function renderInlineEffortSelect(agent) {
    if (!agent || !state.token) return "";
    const cur = state.agentEfforts[agent.id] || "medium";
    return `<select data-inline-effort="${esc(agent.id)}" class="input" title="${esc(tr("chatEffortTitle"))}" style="width:auto;min-height:30px;padding:2px 8px;font-size:12px">
      <option value="low" ${cur === "low" ? "selected" : ""}>Effort: low</option>
      <option value="medium" ${cur === "medium" ? "selected" : ""}>Effort: medium</option>
      <option value="high" ${cur === "high" ? "selected" : ""}>Effort: high</option>
      <option value="max" ${cur === "max" ? "selected" : ""}>Effort: max</option>
    </select>`;
  }

  // SUBSCRIPTION LIMITS: percentages come from each profile's own CLI, never from our token counts.
  const LIMITS_STALE_SECONDS = 15 * 60;
  const limitProfiles = () => state.profiles.filter((p) => p.kind === "claude_cli" || p.kind === "codex_cli");
  const limitTone = (pct) => (pct >= 85 ? "t-bad" : pct >= 60 ? "t-warn" : "t-ok");
  function limitWindowLabel(w) {
    if (w.key === "five_hour") return tr("lmWin5h");
    if (w.key === "seven_day") return tr("lmWinWeek");
    if (w.key === "seven_day_model") return tr("lmWinWeekModel", { scope: w.scope || "model" });
    return tr("lmWinOther");
  }
  function limitReset(w) {
    if (w.resets_text) return tr("lmResets", { when: w.resets_text });
    if (!w.resets_at) return "";
    return tr("lmResets", { when: new Date(w.resets_at * 1000).toLocaleString([], { day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" }) });
  }
  function limitProblem(report) {
    if (!report) return "";
    if (report.state === "login_required") return tr("lmLoginNeeded");
    if (report.state === "login_without_limits") return tr("lmNoLimitsReported");
    if (report.state === "unavailable") return tr("lmUnavailable");
    return "";
  }

  async function refreshLimits(profileId) {
    if (!state.token || !state.orgId || state.limitsPending[profileId]) return;
    const token = state.token, org = state.orgId;
    state.limitsAsked[profileId] = Date.now();
    state.limitsPending[profileId] = true;
    render();
    try {
      const res = await apiFetch(`/v1/orgs/${org}/profiles/${profileId}/limits`, { method: "POST" });
      if (token === state.token && org === state.orgId) state.limits[profileId] = res.data;
    } catch (err) {
      if (token === state.token && err.status !== 429) showToast(tr("toLimitsFail", { err: errText(err) }), "bad");
    } finally {
      delete state.limitsPending[profileId];
      if (token === state.token) render();
    }
  }

  async function loadLimits() {
    const token = state.token, org = state.orgId;
    for (const p of limitProfiles()) {
      const cached = await safeGet(`/v1/orgs/${org}/profiles/${p.id}/limits`, null);
      if (token !== state.token || org !== state.orgId) return;
      if (!cached || typeof cached !== "object") continue;
      if (cached.report) state.limits[p.id] = cached;
      const age = Date.now() / 1000 - Number(cached.observed_at || 0);
      // One automatic read per profile and quarter hour; each one starts a short-lived CLI pod.
      const askedLately = Date.now() - (state.limitsAsked[p.id] || 0) < LIMITS_STALE_SECONDS * 1000;
      if (age > LIMITS_STALE_SECONDS && !askedLately) await refreshLimits(p.id);
    }
  }

  function renderProviderQuotaPills() {
    return limitProfiles().map((p) => {
      const report = state.limits[p.id] && state.limits[p.id].report;
      const windows = report && report.state === "ok" ? report.windows.slice(0, 2) : [];
      const text = windows.length
        ? windows.map((w) => `${limitWindowLabel(w)} ${w.used_percent} %`).join(" · ")
        : state.limitsPending[p.id] ? tr("lmReading") : limitProblem(report) || tr("lmNotRead");
      const tone = windows.length ? limitTone(Math.max(...windows.map((w) => w.used_percent))) : "t-mute";
      return `<button class="chip ${tone}" data-nav="usage" type="button" style="cursor:pointer;border:0">${esc(p.name)}: ${esc(text)}</button>`;
    }).join("");
  }

  function renderLimitCards() {
    const profiles = limitProfiles();
    if (!profiles.length) return `<p class="muted small">${esc(tr("lmAddProfile"))}</p>`;
    return profiles.map((p) => {
      const entry = state.limits[p.id];
      const report = entry && entry.report;
      const pending = Boolean(state.limitsPending[p.id]);
      let body;
      if (report && report.state === "ok") {
        body = report.windows.map((w) => `
          <div style="display:flex;flex-direction:column;gap:5px">
            <div style="display:flex;justify-content:space-between;gap:8px"><span>${esc(limitWindowLabel(w))}</span><b class="num">${esc(w.used_percent)} % porabljeno</b></div>
            <div class="bar-track" role="progressbar" aria-label="${esc(`${p.name} · ${limitWindowLabel(w)}`)}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${esc(w.used_percent)}"><div class="bar-fill ${w.used_percent >= 85 ? "warn" : "ok"}" style="width:${Math.max(1, Math.min(100, w.used_percent))}%"></div></div>
            <span class="muted small">${esc(limitReset(w))}</span>
          </div>`).join("");
      } else if (report && report.state === "login_without_limits") {
        body = `<p class="small">${tr("lmSetupToken")}</p>`;
      } else if (report && report.state === "login_required") {
        body = `<p class="small">${esc(tr("lmReLogin"))}</p>`;
      } else {
        body = `<p class="muted small">${pending ? tr("lmAsking") : report ? tr("lmNoReport") : tr("lmNotReadCap")}</p>`;
      }
      const needsLogin = report && (report.state === "login_required" || report.state === "login_without_limits");
      return `
        <div class="card" style="padding:16px;display:flex;flex-direction:column;gap:12px">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px"><h3>${esc(p.name)}</h3><span class="muted small">${esc(fmtDriverKind(p.kind).label)}</span></div>
          ${body}
          <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:auto">
            ${needsLogin ? `<button class="btn primary sm" data-cli-login="${esc(p.id)}" type="button">${esc(tr("lxSignInAgain"))}</button>` : ""}
            <button class="btn sm" data-limits-refresh="${esc(p.id)}" type="button" ${pending ? "disabled" : ""}>${pending ? tr("lmReadingCap") : tr("lmRefresh")}</button>
            ${entry && entry.observed_at ? `<span class="muted small">prebrano ${esc(new Date(entry.observed_at * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }))}</span>` : ""}
          </div>
        </div>`;
    }).join("");
  }

  function updateHeaderMetrics() {
    const m = computeMetrics();
    const tpmEl = document.getElementById("hdr-tpm");
    const tpsEl = document.getElementById("hdr-tps");
    if (tpmEl) tpmEl.textContent = fmtNum(m.tpm);
    if (tpsEl) tpsEl.textContent = `${m.avgTps} tok/s`;
    const authDot = document.getElementById("auth-dot");
    const authLabel = document.getElementById("auth-label");
    if (authDot) authDot.classList.toggle("live", Boolean(state.token));
    if (authLabel) authLabel.textContent = state.token ? tr("connected") : tr("login");
    const langBtn = document.getElementById("btn-lang");
    if (langBtn) langBtn.textContent = state.lang.toUpperCase();

    // Update persistent global background activity pill across all pages
    const bgPill = document.getElementById("bg-activity-pill");
    const bgText = document.getElementById("bg-activity-text");
    if (bgPill && bgText) {
      const presetPulls = (state.localModelsStatus && Array.isArray(state.localModelsStatus.models))
        ? state.localModelsStatus.models.filter((x) => x.pulling)
        : [];
      const customPulls = (state.ollamaRuntime && Array.isArray(state.ollamaRuntime.pulls))
        ? state.ollamaRuntime.pulls.filter((x) => x.pulling)
        : [];
      const startingVms = (state.desktopContainers && Array.isArray(state.desktopContainers.containers))
        ? state.desktopContainers.containers.filter((c) => c.state === "starting")
        : [];
      const activeTasks = (state.tasks || []).filter((t) => t.state === "running" || t.state === "queued");

      const working = workingAgents(activeTasks);
      state.bgActivityAgent = working[0] || null;
      if (working.length) {
        bgText.textContent = `${agentName(working[0])} ${tr("agentWorking")}${working.length > 1 ? ` (+${working.length - 1})` : ""}`;
        state.bgActivityTargetView = "chat";
        bgPill.hidden = false;
      } else if (presetPulls.length || customPulls.length) {
        const p = presetPulls[0] || customPulls[0];
        const name = (p.display_name || p.model_tag || p.id || "Model").split("/").pop();
        const pct = p.pull_percent != null ? p.pull_percent : (p.percent || 0);
        const total = presetPulls.length + customPulls.length;
        bgText.textContent = `${name} · ${pct}%${total > 1 ? ` (+${total - 1})` : ""}`;
        state.bgActivityTargetView = "profiles";
        bgPill.hidden = false;
      } else if (state.ollamaRuntime && state.ollamaRuntime.state === "starting") {
        bgText.textContent = tr("lmOllamaStarting", { pct: state.ollamaRuntime.progress_percent || 0 });
        state.bgActivityTargetView = "profiles";
        bgPill.hidden = false;
      } else if (startingVms.length) {
        const vmName = startingVms[0].name.replace(/^botbook-desktop-/, "");
        bgText.textContent = tr("bgDeskStarting", { name: vmName });
        state.bgActivityTargetView = "machines";
        bgPill.hidden = false;
      } else {
        bgPill.hidden = true;
      }
    }
  }

  // Agents with a running or queued task, running ones first; a message being sent counts too.
  function workingAgents(activeTasks) {
    const ordered = [...activeTasks].sort((a, b) => (a.state === "running" ? 0 : 1) - (b.state === "running" ? 0 : 1));
    const ids = ordered.map((t) => t.agentId);
    if (state.chatThinking) ids.push(state.chatThinking.agentId);
    return [...new Set(ids.filter(Boolean))];
  }

  async function openAgentChat(agentId) {
    state.selectedSessionAgentId = agentId;
    state.mainChatAgentId = agentId;
    const first = state.sessions.find((s) => s.agent_id === agentId);
    state.activeSessionId = first ? first.id : null;
    state.view = "chat";
    render();
    await loadActiveSessionMessages();
  }

  async function apiFetch(path, opts = {}) {
    const headers = Object.assign({ Accept: "application/json" }, opts.headers || {});
    if (state.token) headers.Authorization = `Bearer ${state.token}`;
    if (opts.body && !headers["Content-Type"]) headers["Content-Type"] = "application/json";
    const res = await fetch(path, {
      method: opts.method || "GET",
      headers,
      body: opts.body ? JSON.stringify(opts.body) : undefined,
      // The API authenticates by header; only a call which must receive a cookie asks for it.
      credentials: opts.credentials || "omit"
    });
    const text = await res.text();
    let json = null;
    try { json = text ? JSON.parse(text) : null; } catch (_) {}
    if (!res.ok) {
      const error = new Error((json && json.error) || `HTTP ${res.status}`);
      error.status = res.status;
      throw error;
    }
    return { data: json, headers: res.headers };
  }

  // Server errors arrive as codes; show the text of the chosen language when there is one.
  function errText(err) {
    const code = String((err && err.message) || "");
    return T.sl[`err_${code}`] ? tr(`err_${code}`) : code;
  }

  async function safeGet(path, fallback) {
    const key = `${state.token} ${path}`;
    try {
      const r = await apiFetch(path);
      lastRead.set(key, r.data);
      neverRead.delete(key);
      return r.data;
    } catch (err) {
      // 403 and 404 are answers: there is nothing here for this caller.
      if (err.status === 403 || err.status === 404) { lastRead.delete(key); neverRead.delete(key); return fallback; }
      if (Date.now() - readWarnedAt > 15000) { readWarnedAt = Date.now(); showToast(`${tr("loadFailed")} (${errText(err)})`, "bad"); }
      if (lastRead.has(key)) return lastRead.get(key);
      neverRead.add(key);
      return fallback;
    }
  }

  // One refresh runs at a time; events that arrive meanwhile ask for one more run after it,
  // so a burst of dashboard.refresh events cannot cancel every run before it renders.
  let refreshRun = null;
  function refreshFromApi() {
    const key = `${state.token}|${state.orgId}`;
    if (refreshRun && refreshRun.key === key) { refreshRun.again = true; return refreshRun.promise; }
    const run = { key, again: false, promise: null };
    run.promise = runRefresh().finally(() => {
      if (refreshRun !== run) return;
      refreshRun = null;
      if (run.again) refreshFromApi();
    });
    refreshRun = run;
    return run.promise;
  }

  async function runRefresh() {
    if (!state.token || !state.orgId) return;
    const o = state.orgId, token = state.token;
    const generation = ++refreshGeneration;
    const current = () => token === state.token && o === state.orgId && generation === refreshGeneration;
    try {
      const [
        me, profs, agents, taskPage, sessions, presets,
        runtimeCaps, charter, node, depts, rooms, scheds,
        bridges, tg, mail, hooks, rdNodes,
        tokens, prefs, budget, budgetUsage, ineff, localModStatus, usersList, backupsList, sandboxBindings, desktopStatus, passkeysList, ollamaRt, vaultsData, catalogData, effortsData, dirData, accessData, lettaData, pluginsData, proactData
      ] = await Promise.all([
        apiFetch(`/v1/orgs/${o}/auth/me`).then((r) => r.data),
        safeGet(`/v1/orgs/${o}/profiles`, []),
        safeGet(`/v1/orgs/${o}/agents`, []),
        safeGet(`/v1/orgs/${o}/tasks`, { tasks: [] }),
        safeGet(`/v1/orgs/${o}/sessions`, []),
        safeGet(`/v1/orgs/${o}/models/presets`, []),
        safeGet(`/v1/orgs/${o}/runtime`, null),
        safeGet(`/v1/orgs/${o}/charter`, { purpose: "", instructions: "", revision: 0 }),
        safeGet(`/v1/orgs/${o}/node`, { node_id: null, label: "" }),
        safeGet(`/v1/orgs/${o}/departments`, []),
        safeGet(`/v1/orgs/${o}/collaboration/rooms`, []),
        safeGet(`/v1/orgs/${o}/scheduled-agent-tasks`, []),
        safeGet(`/v1/orgs/${o}/collaboration/bridges`, []),
        safeGet(`/v1/orgs/${o}/channels/telegram`, []),
        safeGet(`/v1/orgs/${o}/mail/rules`, []),
        safeGet(`/v1/orgs/${o}/webhooks`, []),
        safeGet(`/v1/orgs/${o}/remote-desktop/nodes`, []),
        safeGet(`/v1/orgs/${o}/tokens`, []),
        safeGet(`/v1/orgs/${o}/preferences`, null),
        safeGet(`/v1/orgs/${o}/budgets/organization`, null),
        safeGet(`/v1/orgs/${o}/budgets/organization/usage`, null),
        safeGet(`/v1/orgs/${o}/inefficiency`, null),
        safeGet(`/v1/orgs/${o}/local-models/status`, null),
        safeGet(`/v1/orgs/${o}/users`, []),
        safeGet(`/v1/orgs/${o}/backups`, []),
        safeGet(`/v1/orgs/${o}/sandbox-bindings`, { agents: {}, departments: {} }),
        safeGet(`/v1/orgs/${o}/desktop-containers`, { enabled: false, docker_reachable: false, containers: [] }),
        safeGet(`/v1/orgs/${o}/auth/passkeys`, []),
        safeGet(`/v1/orgs/${o}/local-models/runtime`, { state: "stopped", progress_percent: 0, message: "", logs: "" }),
        safeGet(`/v1/orgs/${o}/vaults`, { vaults: [], universal_skill: null }),
        safeGet(`/v1/orgs/${o}/catalog`, []),
        safeGet(`/v1/orgs/${o}/agents/efforts`, { efforts: {}, models: {} }),
        safeGet(`/v1/orgs/${o}/agent-directory`, { agents: [] }),
        safeGet(`/v1/orgs/${o}/access`, null),
        safeGet(`/v1/orgs/${o}/letta`, null),
        safeGet(`/v1/orgs/${o}/plugins`, null),
        safeGet(`/v1/orgs/${o}/agents/proactivity`, null)
      ]);

      if (!current()) return;
      if (me && me.organization) {
        state.orgName = me.organization.name || state.orgName;
        const orgEl = document.getElementById("org-name");
        if (orgEl) orgEl.textContent = state.orgName;
      }
      if (me && me.actor) {
        state.actor = me.actor;
        state.roleLabel = `${me.actor.role} · ${me.actor.scope}`;
        const roleEl = document.getElementById("org-role");
        if (roleEl) roleEl.textContent = state.roleLabel;
      }
      state.presets = Array.isArray(presets) && presets.length ? presets : DEFAULT_PRESETS;
      state.runtimeCaps = runtimeCaps;
      state.charter = charter || { purpose: "", instructions: "", revision: 0 };
      state.node = node || { node_id: null, label: "" };
      // The API calls a department's agents `members`.
      state.departments = Array.isArray(depts) ? depts.map((d) => ({ ...d, agents: d.members || d.agents || [] })) : [];
      state.rooms = Array.isArray(rooms) ? rooms : [];
      state.scheduledTasks = Array.isArray(scheds) ? scheds : [];
      // null means unread (not an administrator, or the read failed): the form is then not offered.
      state.proactivity = Array.isArray(proactData) ? Object.fromEntries(proactData.map((p) => [p.agent_id, p])) : null;
      state.bridges = Array.isArray(bridges) ? bridges : [];
      state.telegramChannels = Array.isArray(tg) ? tg : [];
      state.mailRules = Array.isArray(mail) ? mail : [];
      state.webhooks = Array.isArray(hooks) ? hooks : [];
      state.remoteNodes = Array.isArray(rdNodes) ? rdNodes : [];
      state.desktopContainers = desktopStatus || { enabled: false, docker_reachable: false, containers: [] };
      state.passkeys = Array.isArray(passkeysList) ? passkeysList : [];
      if (state.view === "security") loadTrash();
      state.ollamaRuntime = ollamaRt || { state: "stopped", progress_percent: 0, message: "", logs: "", gpu_detected: false, gpu_vendor: "none", gpu_summary: "" };
      // A restart with the box unticked moves Ollama to the CPU, so tick it when a GPU exists.
      if (!state._gpuVendorTouched) state.useGpu = Boolean(state.ollamaRuntime.gpu_detected);
      if (!state._gpuVendorTouched && state.ollamaRuntime.gpu_vendor && state.ollamaRuntime.gpu_vendor !== "none") {
        state.gpuVendor = state.ollamaRuntime.gpu_vendor;
      }
      state.localModelsStatus = localModStatus;
      state.vaultsState = vaultsData && Array.isArray(vaultsData.vaults) ? vaultsData : { vaults: [], universal_skill: null };
      // Only administrators can read it; for everyone else the card stays hidden.
      state.letta = lettaData && Array.isArray(lettaData.servers) ? lettaData : null;
      state.plugins = pluginsData && Array.isArray(pluginsData.plugins) ? pluginsData : null;
      state.catalogItems = Array.isArray(catalogData) ? catalogData : [];
      state.agentEfforts = (effortsData && effortsData.efforts) || {};
      state.webOff = (effortsData && effortsData.web_off) || [];
      state.webFetchOn = (effortsData && effortsData.web_fetch_on) || null;
      state.agentModels = (effortsData && effortsData.models) || {};
      state.backupModels = (effortsData && effortsData.backup_models) || {};
      state.agentActivity = (effortsData && effortsData.activity) || {};
      const dirMap = {};
      if (dirData && Array.isArray(dirData.agents)) {
        for (const entry of dirData.agents) {
          dirMap[entry.agent_id] = { description: entry.description || "", revision: entry.revision || 0 };
        }
      }
      state.agentDirectory = dirMap;
      state.tokens = Array.isArray(tokens) ? tokens : [];
      if (prefs) state.preferences = prefs;
      state.access = accessData && Array.isArray(accessData.accounts) ? accessData : null;
      state.orgBudget = budget;
      state.orgBudgetUsage = budgetUsage;
      state.inefficiency = ineff;
      state.users = Array.isArray(usersList) ? usersList : [];
      state.backups = Array.isArray(backupsList) ? backupsList : [];
      const deskMap = {};
      if (sandboxBindings && sandboxBindings.agents) {
        for (const [aid, nid] of Object.entries(sandboxBindings.agents)) deskMap[`agent:${aid}`] = nid;
      }
      if (sandboxBindings && sandboxBindings.departments) {
        for (const [did, nid] of Object.entries(sandboxBindings.departments)) deskMap[`dept:${did}`] = nid;
      }
      state.deskAssignments = deskMap;
      try {
        const mr = await fetch("/metrics", {
          headers: { Authorization: `Bearer ${state.token}`, "X-Organization-ID": o },
          credentials: "omit"
        });
        if (mr.ok) {
          const metrics = await mr.text();
          if (!current()) return;
          state.serverMetricsText = metrics;
        }
      } catch (_) {}

      if (!current()) return;
      if (Array.isArray(profs)) {
        const realProfs = profs.filter((pv) => ((pv.profile || pv).kind || "") !== "mock");
        const loadedProfiles = await Promise.all(realProfs.map(async (pv) => {
          const p = pv.profile || pv;
          const cached = state.profileRuntimeCache[p.id] || null;
          let model = p.kind;
          let origin = p.kind === "openai_endpoint" ? "http://127.0.0.1:11434" : `sandbox/${p.kind}`;
          let endpointRev = 0;
          let endpoint = null;
          let status;
          if (pv.execution_available === true) {
            status = "ready";
            state.profileRuntimeCache[p.id] = { status: "ready", note: null };
          } else if (pv.execution_available === false) {
            status = pv.unavailable_reason || "unavailable";
            if (status !== "runtime_check_required") {
              state.profileRuntimeCache[p.id] = { status, note: null };
            }
          } else if (cached && cached.status) {
            status = cached.status;
          } else {
            status = pv.unavailable_reason || "runtime_check_required";
          }
          if (p.kind === "openai_endpoint") {
            const ep = await safeGet(`/v1/orgs/${o}/profiles/${p.id}/endpoint`, null);
            if (ep) {
              model = ep.model || model;
              origin = ep.origin || origin;
              endpointRev = ep.revision || 0;
              endpoint = ep;
              status = ep.enabled ? "ready" : "disabled";
            } else {
              status = "unconfigured";
            }
          }
          const dk = fmtDriverKind(p.kind);
          const note = (cached && cached.note) || (status === "ready" ? `${dk.label} · povezan` : `${dk.label}`);
          return {
            id: p.id, name: p.name, kind: p.kind, model, origin, endpointRev, endpoint, status, tps: 0, tpm: 0, note,
            subscriptionOptIn: Boolean(p.subscription_opt_in)
          };
        }));
        if (!current()) return;
        state.profiles = loadedProfiles;
      }

      if (!current()) return;
      if (Array.isArray(agents)) {
        const coords = [[50, 24], [24, 66], [76, 66], [24, 28], [76, 28], [50, 74]];
        const colors = ["#3D63DD", "#14633B", "#7C3AED", "#B45309", "#0E7490", "#BE185D"];
        const loadedAgents = await Promise.all(agents.map(async (a, idx) => {
          const prof = state.profiles.find((p) => p.id === a.profile_id);
          const dash = await safeGet(`/v1/orgs/${o}/agents/${a.id}/dashboard`, null);
          const hasDashboard = Boolean(dash && dash.enabled && dash.code && dash.code.trim());
          const dir = state.agentDirectory[a.id] || { description: "", revision: 0 };
          const desc = dir.description || a.description || "";
          const customModel = state.agentModels[a.id] || "";
          return {
            id: a.id, name: a.name,
            description: desc,
            descriptionRevision: dir.revision || 0,
            role: desc || "Agent",
            profileId: a.profile_id,
            customModel,
            model: customModel || (prof ? prof.model : tr("ovMockModel")),
            status: prof ? prof.status : "active",
            hasDashboard,
            dashboardTitle: (dash && dash.title) || "",
            x: coords[idx % coords.length][0], y: coords[idx % coords.length][1],
            color: colors[idx % colors.length], tps: 0
          };
        }));
        if (!current()) return;
        // Defaults use the first agent: put the hidden mock-profile agent behind real ones.
        const usable = (a) => (state.profiles.some((p) => p.id === a.profileId) ? 0 : 1);
        state.agents = loadedAgents.sort((a, b) => usable(a) - usable(b));
        // The saved main-chat choice; an agent which no longer exists falls back to the first one.
        if (!state.mainChatAgentId) try { state.mainChatAgentId = localStorage.getItem("botbook_main_agent_id"); } catch (_) {}
        }

      const rawTasks = (taskPage && Array.isArray(taskPage.tasks)) ? taskPage.tasks : [];
      state.tasks = rawTasks.map((t) => {
        const ag = state.agents.find((a) => a.id === t.agent_id);
        const prof = state.profiles.find((p) => p.id === t.profile_id);
        return {
          id: t.id,
          agentId: t.agent_id || null,
          title: `${t.execution_kind || "agent"} · ${String(t.id).slice(0, 8)}`,
          agent: ag ? ag.name : String(t.agent_id || "").slice(0, 8),
          model: (ag && ag.model) || (prof ? prof.model : String(t.profile_id || "").slice(0, 8)),
          state: t.state, error: t.error || null,
          updated: t.created_at ? new Date(t.created_at * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : ""
        };
      });

      state.sessions = Array.isArray(sessions) ? sessions : [];
      reconcileChatSession();
      await loadActiveSessionMessages(false);
      if (!current()) return;

      // Settled by its task whichever session is open; the reply count only means something in its own session.
      if (state.chatThinking) {
        const botCount = state.chatMessages.filter((m) => m.role !== "user").length;
        const elapsedMs = Date.now() - state.chatThinking.startedAt;
        const anyRunning = state.tasks.some((t) => t.state === "running" || t.state === "queued");
        const sent = state.tasks.find((t) => t.id === state.chatThinking.taskId);
        const sentSettled = Boolean(sent && sent.state !== "running" && sent.state !== "queued");
        const replied = state.chatThinking.sessionId === state.activeSessionId && botCount > state.chatThinking.prevBotCount;
        if (sentSettled || replied || (!anyRunning && elapsedMs > 5000)) {
          stopChatThinking();
        }
      }

      const anyPulling = Boolean(
        (state.localModelsStatus && Array.isArray(state.localModelsStatus.models) && state.localModelsStatus.models.some((m) => m.pulling))
        || (state.ollamaRuntime && Array.isArray(state.ollamaRuntime.pulls) && state.ollamaRuntime.pulls.some((p) => p.pulling))
      );
      const anyDesktopStarting = Boolean(
        state.desktopContainers && Array.isArray(state.desktopContainers.containers)
        && state.desktopContainers.containers.some((c) => c.state === "starting")
      );
      const anyTaskRunning = state.tasks.some((t) => t.state === "running" || t.state === "queued");
      if (state.ollamaRuntime.state === "starting" || anyPulling || anyDesktopStarting || anyTaskRunning || state.chatThinking) {
        if (!state.ollamaPollTimer) {
          const delay = (state.chatThinking || anyTaskRunning) ? 1800 : 2500;
          state.ollamaPollTimer = setTimeout(() => { state.ollamaPollTimer = null; refreshFromApi(); }, delay);
        }
      } else if (state.ollamaPollTimer) {
        clearTimeout(state.ollamaPollTimer);
        state.ollamaPollTimer = null;
      }

      if (!state.rooms.some((room) => room.id === state.activeRoomId)) setActiveRoom(state.rooms.length ? state.rooms[0].id : null);
      if (state.activeRoomId) {
        const roomId = state.activeRoomId;
        const rPage = await safeGet(`/v1/orgs/${o}/collaboration/rooms/${roomId}/messages`, { messages: [] });
        if (!current() || roomId !== state.activeRoomId) return;
        state.roomMessages = visibleMessages(rPage);
        await loadRoomQuestions(false);
      } else {
        state.roomMessages = [];
        state.roomQuestions = [];
        state.questionsLoadedRoom = null;
      }

      if (!current()) return;
      // Per-profile usage -> real TPM & tok/s (fetched in parallel for speed)
      const attempts = [];
      const nowSec = Math.floor(Date.now() / 1000);
      await Promise.all(state.profiles.map(async (p) => {
        const u = await safeGet(`/v1/orgs/${o}/profiles/${p.id}/usage`, null);
        if (u && Array.isArray(u.attempts)) {
          let recentTok = 0, tpsSum = 0, tpsCnt = 0;
          for (const att of u.attempts) {
            attempts.push(Object.assign({ model: p.model || p.name }, att));
            if (att.tokens) {
              const ts = att.finished_at || att.started_at || nowSec;
              if (nowSec - ts <= 300) recentTok += Number(att.tokens.input || 0) + Number(att.tokens.output || 0);
              if (att.finished_at && att.started_at && att.finished_at > att.started_at && att.tokens.output > 0) {
                tpsSum += att.tokens.output / Math.max(1, att.finished_at - att.started_at);
                tpsCnt += 1;
              }
            }
          }
          p.tpm = Math.round(recentTok / 5);
          p.tps = tpsCnt > 0 ? Math.round(tpsSum / tpsCnt) : 0;
        }
      }));
      if (!current()) return;
      attempts.sort((a, b) => (b.started_at || 0) - (a.started_at || 0));
      state.attempts = attempts;
      for (const a of state.agents) {
        const prof = state.profiles.find((p) => p.id === a.profileId);
        if (prof) a.tps = prof.tps;
      }
      state.tpmSeries = tokensPerMinute(attempts, nowSec);
      render();
      if (!state.limitsLoading) {
        state.limitsLoading = true;
        loadLimits().then(() => { state.limitsLoading = false; if (current()) render(); },
          () => { state.limitsLoading = false; });
      }
    } catch (err) {
      if (!current()) return;
      if (err.status === 401) {
        stopSse();
        clearSession();
        render();
        return;
      }
      showToast(errText(err));
    }
  }

  // SSE fields are interpreted only after a complete frame, never by searching payload text.
  function createSseParser(onEvent) {
    let line = "", event = "", data = [], dataLength = 0, skipLf = false;
    const consumeLine = () => {
      if (!line) {
        if (data.length) onEvent({ event: event || "message", data: data.join("\n") });
        event = ""; data = []; dataLength = 0;
      } else if (line[0] !== ":") {
        const colon = line.indexOf(":");
        const field = colon < 0 ? line : line.slice(0, colon);
        let value = colon < 0 ? "" : line.slice(colon + 1);
        if (value.startsWith(" ")) value = value.slice(1);
        if (field === "event") event = value;
        if (field === "data") {
          dataLength += value.length + 1;
          if (dataLength > 65536) throw new Error("SSE frame exceeds limit");
          data.push(value);
        }
      }
      line = "";
    };
    return (text) => {
      for (const ch of text) {
        if (skipLf && ch === "\n") { skipLf = false; continue; }
        skipLf = false;
        if (ch === "\r" || ch === "\n") {
          consumeLine();
          skipLf = ch === "\r";
        } else {
          line += ch;
          if (line.length > 16384) throw new Error("SSE line exceeds limit");
        }
      }
    };
  }

  function startSse() {
    stopSse();
    if (!state.token || !state.orgId) return;
    const token = state.token, org = state.orgId;
    const controller = new AbortController();
    state.sseController = controller;
    const current = () => state.sseController === controller && state.token === token
      && state.orgId === org && !controller.signal.aborted;
    let reconnect = true;
    fetch(`/v1/orgs/${org}/dashboard/events`, {
      headers: { Authorization: `Bearer ${token}`, "X-Organization-ID": org, Accept: "text/event-stream" },
      credentials: "omit",
      signal: controller.signal
    }).then(async (res) => {
      if (!current()) return;
      if (res.status === 401) { reconnect = false; clearSession(); render(); return; }
      if (res.status === 403 || res.status === 204) { reconnect = false; return; }
      if (!res.ok || !res.body || !(res.headers.get("content-type") || "").startsWith("text/event-stream")) return;
      state.sseRetryDelay = 2000;
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      const parse = createSseParser((event) => {
        if (current() && event.event === "dashboard.refresh") refreshFromApi();
      });
      try {
        while (current()) {
          const { done, value } = await reader.read();
          if (!current()) return;
          if (done) { parse(decoder.decode()); break; }
          parse(decoder.decode(value, { stream: true }));
        }
      } finally {
        await reader.cancel().catch(() => {});
        reader.releaseLock();
      }
    }).catch(() => {}).finally(() => {
      if (!current()) return;
      if (!reconnect) { state.sseController = null; return; }
      const delay = state.sseRetryDelay;
      state.sseRetryDelay = Math.min(delay * 2, 30000);
      state.sseRetryTimer = setTimeout(() => {
        state.sseRetryTimer = null;
        if (current()) startSse();
      }, delay);
    });
  }

  function stopSse() {
    if (state.sseRetryTimer) { clearTimeout(state.sseRetryTimer); state.sseRetryTimer = null; }
    if (state.sseController) { state.sseController.abort(); state.sseController = null; }
  }

  // NAVIGATION
  function renderNav() {
    const awaitingTasks = state.tasks.filter((t) => t.state === "awaiting_approval").length;
    const runningDesktops = ((state.desktopContainers && state.desktopContainers.containers) || []).filter((c) => c.state === "running").length;
    const ollamaPulling = Boolean(
      (state.localModelsStatus && Array.isArray(state.localModelsStatus.models) && state.localModelsStatus.models.some((m) => m.pulling))
      || (state.ollamaRuntime && Array.isArray(state.ollamaRuntime.pulls) && state.ollamaRuntime.pulls.some((p) => p.pulling))
    );
    const ollamaUp = Boolean((state.localModelsStatus && state.localModelsStatus.reachable) || (state.ollamaRuntime && state.ollamaRuntime.state === "running"));

    const groups = [
      {
        title: tr("navWork"),
        items: [
          { id: "main_chat", label: state.lang === "sl" ? "Glavni chat" : "Main chat", icon: "sparkles" },
          { id: "coding", label: tr("codeNav"), icon: "bolt" },
          { id: "chat", label: tr("chat"), icon: "chat" },
          { id: "world", label: tr("world"), icon: "net", count: state.agents.length || null },
          { id: "tasks", label: tr("tasks"), icon: "tasks", badge: awaitingTasks }
        ]
      },
      {
        title: tr("navCollab"),
        items: [
          { id: "profiles", label: tr("profiles"), icon: "cpu", dot: ollamaPulling ? "warn" : (ollamaUp ? "ok" : null) },
          { id: "machines", label: tr("mcDesktopsRemote"), icon: "monitor", okBadge: runningDesktops || null },
          { id: "vaults", label: tr("vtTitle"), icon: "book" }
        ]
      },
      {
        title: tr("navSystem"),
        items: [
          { id: "overview", label: tr("overview"), icon: "home" },
          { id: "usage", label: tr("usage"), icon: "bars" },
          { id: "rooms", label: tr("rooms"), icon: "rooms" },
          { id: "integrations", label: tr("integrations"), icon: "link" },
          { id: "security", label: tr("security"), icon: "shield" }
        ]
      }
    ];

    const activeItem = groups.flatMap((g) => g.items).find((it) => it.id === state.view);
    const crumbEl = document.getElementById("hdr-page-title");
    if (crumbEl) crumbEl.textContent = activeItem ? activeItem.label : (state.view === "agent_dashboard" ? "Agent Dashboard" : "");

    const side = document.getElementById("sidebar");
    side.classList.toggle("collapsed", state.navCollapsed);
    side.innerHTML = groups.map((g) => `
      <div>
        <div class="eyebrow navgroup">${esc(g.title)}</div>
        ${g.items.map((it) => `
          <button class="navitem ${state.view === it.id ? "active" : ""}" data-nav="${it.id}" title="${esc(it.label)}" type="button" aria-current="${state.view === it.id ? "page" : "false"}">
            ${svgIcon(it.icon, 18)}
            <span class="navlabel">${esc(it.label)}</span>
            ${it.badge ? `<span class="chip t-warn navlabel navbadge">${it.badge}</span>` : ""}
            ${!it.badge && it.okBadge ? `<span class="chip t-ok navlabel navbadge">${it.okBadge}</span>` : ""}
            ${!it.badge && !it.okBadge && it.dot ? `<span class="nav-status-dot ${it.dot} navlabel"></span>` : ""}
            ${!it.badge && !it.okBadge && !it.dot && it.count ? `<span class="chip t-mute navlabel navbadge">${it.count}</span>` : ""}
          </button>
        `).join("")}
      </div>
    `).join("");

    const bottom = document.getElementById("bottom-nav");
    const mobileTabs = [
      { id: "main_chat", label: "Chat", icon: "sparkles" },
      { id: "world", label: tr("lzAgents"), icon: "net" },
      { id: "profiles", label: tr("lzModels"), icon: "cpu" },
      { id: "machines", label: tr("lzDesktops"), icon: "monitor" },
      { id: "more", label: tr("more"), icon: "more" }
    ];
    bottom.innerHTML = mobileTabs.map((it) => {
      const active = state.view === it.id || (it.id === "more" && ["chat", "overview", "tasks", "coding", "vaults", "usage", "rooms", "integrations", "security"].includes(state.view));
      return `<button class="bnav-btn ${active ? "active" : ""}" data-nav="${it.id}" type="button">${svgIcon(it.icon, 20)}<span>${esc(it.label)}</span></button>`;
    }).join("");
  }

  function renderSparklineSvg(values) {
    const w = 520, h = 132, pad = 12;
    const max = Math.max(100, ...values) * 1.12;
    const step = (w - pad * 2) / Math.max(1, values.length - 1);
    const pts = values.map((v, i) => [pad + i * step, h - pad - (v / max) * (h - pad * 2)]);
    const line = pts.map((p, i) => `${i === 0 ? "M" : "L"}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
    const area = `${line} L${pts[pts.length - 1][0].toFixed(1)},${h - pad} L${pts[0][0].toFixed(1)},${h - pad} Z`;
    const last = pts[pts.length - 1];
    return `
      <svg class="spark-svg" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-label="${esc(tr("ixTpmChart"))}">
        <defs><linearGradient id="tpmGrad" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#3D63DD" stop-opacity="0.28"/><stop offset="100%" stop-color="#3D63DD" stop-opacity="0.02"/></linearGradient></defs>
        <path d="${area}" fill="url(#tpmGrad)"/>
        <path d="${line}" fill="none" stroke="#3D63DD" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>
        <circle cx="${last[0].toFixed(1)}" cy="${last[1].toFixed(1)}" r="5" fill="#3D63DD" stroke="#fff" stroke-width="2"/>
      </svg>
    `;
  }

  // 1. OVERVIEW
  function viewOverview() {
    const m = computeMetrics();
    const awaiting = state.tasks.filter((t) => t.state === "awaiting_approval").length;
    const runningVms = ((state.desktopContainers && state.desktopContainers.containers) || []).filter((c) => c.state === "running").length;
    const readyProfiles = state.profiles.filter((p) => p.status === "ready").length;
    const sandbox = sandboxState();
    const needsSetup = state.profiles.length === 0 || state.agents.length === 0;
    return `
      <div class="page"><div class="page-inner">
        <div class="page-head">
          <div>
            <h1>${esc(tr("greeting"))}, ${esc(state.userName)}</h1>
            <p class="muted">${esc(tr("overviewSub"))}</p>
          </div>
          <div class="page-actions">
            <button class="btn primary sm" data-nav="main_chat" type="button">${svgIcon("sparkles", 15)} ${esc(tr("openChat"))}</button>
            <button id="btn-new-agent" class="btn sm" type="button">${svgIcon("plus", 15)} ${esc(tr("chatNewAgent"))}</button>
            <button class="btn sm" data-nav="profiles" type="button">${svgIcon("cpu", 15)} ${esc(tr("ovModels"))}</button>
            <button class="btn sm" data-nav="machines" type="button">${svgIcon("monitor", 15)} ${esc(tr("ovDesktops"))}${runningVms ? ` (${runningVms})` : ""}</button>
          </div>
        </div>

        ${needsSetup ? `
          <section class="card setup-banner rise">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap">
              <div>
                <h2>${esc(tr("ovQuickStart"))}</h2>
                <p class="muted small">${esc(tr("ovQuickText"))}</p>
              </div>
              <span class="chip t-info">${(state.profiles.length ? 1 : 0) + (state.agents.length ? 1 : 0)} / 3 ${esc(tr("ovSteps"))}</span>
            </div>
            <div class="setup-steps">
              <div class="setup-step ${state.profiles.length ? "done" : ""}">
                <span class="setup-step-num">${state.profiles.length ? svgIcon("check", 16) : "1"}</span>
                <b>${esc(tr("ovAddProfile"))}</b>
                <p class="muted small">${esc(tr("rmProviders"))}</p>
                <button class="btn ${state.profiles.length ? "sm" : "primary sm"}" data-open-profile-modal="" type="button">${state.profiles.length ? tr("ovAddAnother") : tr("pfAddProfile")}</button>
              </div>
              <div class="setup-step ${state.agents.length ? "done" : ""}">
                <span class="setup-step-num">${state.agents.length ? svgIcon("check", 16) : "2"}</span>
                <b>${esc(tr("maCreateAgent"))}</b>
                <p class="muted small">${esc(tr("ovAgentText"))}</p>
                <button class="btn ${state.profiles.length && !state.agents.length ? "primary sm" : "sm"}" id="btn-new-agent" type="button">${state.agents.length ? tr("ovAddNew") : tr("maCreateAgent")}</button>
              </div>
              <div class="setup-step ${state.chatMessages.length ? "done" : ""}">
                <span class="setup-step-num">${state.chatMessages.length ? svgIcon("check", 16) : "3"}</span>
                <b>${esc(tr("ovStartChat"))}</b>
                <p class="muted small">${esc(tr("ovChatText"))}</p>
                <button class="btn sm" data-nav="main_chat" type="button">${esc(tr("ovOpenMain"))}</button>
              </div>
            </div>
          </section>
        ` : ""}

        <div class="kpi-grid">
          <button class="card kpi-card interactive rise" data-nav="world" type="button">
            <span class="eyebrow">${esc(tr("ovAgentsProfiles"))}</span>
            <span class="kpi-value" style="color:var(--primary)">${state.agents.length} <span style="font-size:15px;color:var(--muted)">/ ${readyProfiles} ${esc(tr("ovReady"))}</span></span>
            <span class="kpi-sub">${esc(tr("ixDeptManage", { n: state.departments.length }))}</span>
          </button>
          <button class="card kpi-card interactive rise" data-nav="usage" type="button" style="animation-delay:.05s">
            <span class="eyebrow">${esc(tr("kpiTpm"))}</span>
            <span class="kpi-value" style="color:var(--ok-ink)">${fmtNum(m.tpm)} <span style="font-size:15px">TPM</span></span>
            <span class="kpi-sub">${m.avgTps ? tr("ovAvgTps", { n: m.avgTps }) : tr("ovWindow")}</span>
          </button>
          <button class="card kpi-card interactive rise" data-nav="machines" type="button" style="animation-delay:.1s">
            <span class="eyebrow">${esc(tr("ovDesktops"))}</span>
            <span class="kpi-value">${runningVms} <span style="font-size:15px;color:var(--muted)">${esc(tr("ovActive"))}</span></span>
            <span class="kpi-sub">${((state.desktopContainers && state.desktopContainers.containers) || []).length} ${esc(tr("ovTotal"))}</span>
          </button>
          <button class="card kpi-card interactive rise" data-nav="tasks" type="button" style="animation-delay:.15s">
            <span class="eyebrow">${esc(tr("ovTasksSessions"))}</span>
            <span class="kpi-value">${state.tasks.length}</span>
            <span class="kpi-sub">${awaiting ? tr("ovAwaiting", { n: awaiting }) : tr("ovSessions", { n: state.sessions.length })}</span>
          </button>
        </div>

        <div class="two-col">
          <section class="card chart-wrap rise">
            <div class="chart-head">
              <div><h2>${esc(tr("tpmHistory"))}</h2><p class="muted small">${esc(tr("ixPeak"))}: ${fmtNum(Math.max(...state.tpmSeries))} TPM</p></div>
              <button class="btn sm" data-nav="usage" type="button">${esc(tr("usage"))}</button>
            </div>
            ${renderSparklineSvg(state.tpmSeries)}
          </section>

          <section class="card chart-wrap rise">
            <div class="chart-head">
              <h2>${esc(tr("modelThroughput"))}</h2>
              <button class="btn sm" data-nav="profiles" type="button">${esc(tr("profiles"))}</button>
            </div>
            ${state.profiles.length ? state.profiles.slice(0, 5).map((p) => {
              const pct = p.tps ? Math.min(100, Math.max(8, Math.round((p.tps / 90) * 100))) : 0;
              const cls = p.tps >= 60 ? "ok" : (p.tps >= 30 ? "" : "warn");
              const st = fmtProfileStatus(p.status);
              return `
                <div class="bar-row">
                  <div style="display:flex;justify-content:space-between;gap:8px;font-size:13px;align-items:center">
                    <span style="font-weight:600">${esc(p.name)}</span>
                    <span class="chip ${st.tone}" style="font-size:11px;padding:1px 8px">${p.tps ? `${p.tps} tok/s` : esc(st.label)}</span>
                  </div>
                  <div class="bar-track"><div class="bar-fill ${cls}" style="width:${pct}%"></div></div>
                </div>
              `;
            }).join("") : `<p class="muted small">${tr("ovNoProfiles")}</p>`}
          </section>
        </div>

        <div class="two-col">
          <section class="card section-card">
            <h2>${esc(tr("attention"))}</h2>
            <div class="kv"><span>${esc(tr("ovAwaitingTasks"))}</span><button class="chip ${awaiting ? "t-warn" : "t-ok"}" data-nav="tasks" type="button" style="cursor:pointer">${awaiting}</button></div>
            <div class="kv"><span>${esc(tr("ovIsolation"))}</span><span class="chip ${sandbox.chip}">${esc(sandbox.label)}</span></div>
            <div class="kv"><span>${esc(tr("ovRoomsBridges"))}</span><button class="chip t-info" data-nav="rooms" type="button" style="cursor:pointer">${esc(tr("ovCounts", { rooms: state.rooms.length, bridges: state.bridges.length }))}</button></div>
            <div class="kv"><span>${esc(tr("ov7dTokens"))}</span><span class="num" style="font-weight:600">${state.orgBudgetUsage ? fmtNum(state.orgBudgetUsage.observed_tokens || 0) : fmtNum(m.tokens7d)}</span></div>
          </section>

          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center">
              <h2>${esc(tr("recentActivity"))}</h2>
              <button class="btn sm" data-nav="chat" type="button">${esc(tr("chat"))}</button>
            </div>
            ${state.chatMessages.length ? state.chatMessages.slice(-3).map((msg) => {
              const session = state.sessions.find((s) => s.id === state.messagesSessionId);
              const agent = state.agents.find((a) => session && a.id === session.agent_id);
              const who = msg.role === "user" ? state.userName || "Jaz" : (agent ? agent.name : "Agent");
              const task = state.tasks.find((t) => t.id === msg.taskId);
              return `
              <div style="display:flex;gap:10px;align-items:flex-start">
                <span class="avatar" style="background:${msg.role === "user" ? "#ECEEF1" : "#E8EEFF"};color:${msg.role === "user" ? "#1C2024" : "#243EA8"}">${esc(who.slice(0, 1).toUpperCase())}</span>
                <div style="flex:1;min-width:0">
                  <div style="display:flex;justify-content:space-between;font-size:12px"><b>${esc(who)}</b><span class="muted">${esc(msg.role === "user" && task ? task.updated : "")}</span></div>
                  <p class="muted" style="font-size:13px;overflow:hidden;text-overflow:ellipsis;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical">${esc(withoutBrief(msg.text))}</p>
                </div>
              </div>
            `;
            }).join("") : `<p class="muted small">${tr("ovNoMessages")}</p>`}
          </section>
        </div>
      </div></div>
    `;
  }

  // 2A. GLAVNI CHAT (dedicated chat with instant agent switcher + quick edit link)
  function viewMainChat() {
    const mainAgent = state.agents.find((a) => a.id === state.mainChatAgentId) || state.agents[0];
    return `
      <div class="chat-wrap">
        <div class="chat-head">
          <span style="position:relative;display:inline-flex">
            <span class="avatar" style="background:${esc(mainAgent ? mainAgent.color : "#3B5BDB")};color:#fff;width:40px;height:40px;font-size:16px">${esc(mainAgent ? mainAgent.name.slice(0, 1) : "B")}</span>
          </span>
          <div style="min-width:0;margin-right:auto;display:flex;flex-direction:column;gap:2px">
            ${state.agents.length ? `
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <select id="main-chat-agent-switch" class="agent-switch-select" title="${esc(tr("chatPickAgent"))}" aria-label="${esc(tr("chatPickAgent"))}">
                  ${state.agents.map((a) => `<option value="${esc(a.id)}" ${mainAgent && a.id === mainAgent.id ? "selected" : ""}>${esc(a.name)}</option>`).join("")}
                </select>
                <span class="chip t-mute mono" style="font-size:11.5px">${esc(mainAgent ? mainAgent.model : "")}</span>
              </div>
              <p class="muted small">${esc(mainAgent && mainAgent.description ? mainAgent.description.slice(0, 100) : tr("chatDirectHint"))}</p>
            ` : `
              <h2>${esc(tr("chatTitle"))}</h2>
              <p class="muted small">${esc(tr("chatCreateFirstHint"))}</p>
            `}
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
            ${mainAgent && state.sessions.some((s) => s.agent_id === mainAgent.id) ? `<select id="session-select" class="input session-select" aria-label="${esc(tr("sessionPick"))}">${state.sessions.filter((s) => s.agent_id === mainAgent.id).map((s) => `<option value="${esc(s.id)}" ${s.id === state.activeSessionId ? "selected" : ""}>${esc(sessionLabel(s))}</option>`).join("")}</select>` : ""}
            ${renderInlineEffortSelect(mainAgent)}
            ${mainAgent && mainAgent.hasDashboard ? `<button class="btn primary sm" data-open-agent-dash="${esc(mainAgent.id)}" type="button">${svgIcon("bolt", 14)} Dashboard</button>` : ""}
            ${mainAgent ? `<button class="btn sm" data-inspect-agent="${esc(mainAgent.id)}" type="button" title="${esc(tr("chatEditAgentTitle"))}">${svgIcon("sliders", 14)} ${esc(tr("edit"))}</button>` : `<button id="btn-new-agent" class="btn primary sm" type="button">${svgIcon("plus", 14)} ${esc(tr("chatNewAgent"))}</button>`}
          </div>
        </div>

        <div id="chat-scroll" class="chat-scroll">
          <div class="chat-feed">
            ${!state.agents.length ? `
              <div class="empty-state" style="margin-top:24px">
                <div class="empty-icon">${svgIcon("chat", 28)}</div>
                <h3>${esc(tr("chatNoAgentTitle"))}</h3>
                <p class="muted small" style="max-width:420px">${esc(tr("chatNoAgentText"))}</p>
                <div style="display:flex;gap:8px;flex-wrap:wrap;justify-content:center">
                  <button id="btn-new-agent" class="btn primary sm" type="button">${svgIcon("plus", 15)} ${esc(tr("chatCreateFirst"))}</button>
                  <button class="btn sm" data-nav="profiles" type="button">${svgIcon("cpu", 15)} ${esc(tr("chatOpenModels"))}</button>
                </div>
              </div>
            ` : (state.chatMessages.length ? renderChatFeedMessages(mainAgent ? mainAgent.name : "Agent", mainAgent) : `
              <div class="empty-state" style="margin-top:24px">
                <span class="avatar" style="background:${esc(mainAgent.color)};color:#fff;width:48px;height:48px;font-size:20px">${esc(mainAgent.name.slice(0, 1))}</span>
                <h3>${esc(tr("chatWithAgent", { name: mainAgent.name }))}</h3>
                <p class="muted small" style="max-width:460px">${esc(mainAgent.description || tr("chatActiveModel", { model: mainAgent.model }))}</p>
              </div>
            `)}
          </div>
        </div>

        <div class="chat-composer">
          ${mainAgent ? chatModeHtml(mainAgent.id) : ""}
          <form id="chat-form" data-target-agent="${esc(mainAgent ? mainAgent.id : "")}" class="composer-box">
            <textarea id="chat-input" rows="1" placeholder="${esc(tr("chatPlaceholder"))}" ${state.agents.length ? "" : "disabled"}></textarea>
            <button class="btn primary icon" type="submit" aria-label="${esc(tr("send"))}" style="border-radius:50%" ${state.agents.length ? "" : "disabled"}>${svgIcon("send", 18)}</button>
          </form>
          <div class="composer-hint"><span>${esc(tr("chatEnterHint"))}</span><span>${renderProviderQuotaPills()}</span></div>
        </div>
      </div>
    `;
  }

  // 2B. CHAT & SEJE (3-column: Left = Agents + New, Middle = Sessions + New, Right = Chat)
  function viewChat() {
    const selAgentId = state.selectedSessionAgentId || (state.agents[0] ? state.agents[0].id : null);
    const selAgent = state.agents.find((a) => a.id === selAgentId) || state.agents[0];
    const agentSessions = state.sessions.filter((s) => selAgent && s.agent_id === selAgent.id);
    return `
      <div class="sessions-layout">
        <!-- LEFT: AGENTS -->
        <aside class="sess-col" aria-label="${esc(tr("lyAgentList"))}">
          <div class="sess-col-head">
            <span class="eyebrow">${esc(tr("planAgentsWord"))} (${state.agents.length})</span>
            <button id="btn-new-agent" class="btn sm" type="button" style="min-height:28px;padding:0 8px;font-size:12px">${svgIcon("plus", 13)} ${esc(tr("chatNew"))}</button>
          </div>
          <div class="sess-list">
            ${state.agents.length ? state.agents.map((a) => `
              <button class="sess-item ${selAgent && selAgent.id === a.id ? "active" : ""}" data-sess-agent="${esc(a.id)}" type="button">
                <span class="avatar" style="background:${esc(a.color)};color:#fff;width:28px;height:28px;font-size:12px">${esc(a.name.slice(0, 1))}</span>
                <span style="min-width:0;flex:1;overflow:hidden">
                  <span style="display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(a.name)}</span>
                  <span class="muted" style="display:block;font-size:11px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(a.model)}</span>
                </span>
              </button>
            `).join("") : `<div class="muted small" style="padding:10px">${tr("chatNoAgents")}</div>`}
          </div>
        </aside>

        <!-- MIDDLE: SESSIONS FOR SELECTED AGENT -->
        <aside class="sess-col" aria-label="${esc(tr("rmAgentSessions"))}">
          <div class="sess-col-head">
            <span class="eyebrow">${esc(tr("rmSessions"))}</span>
            <button id="btn-new-session" data-for-agent="${esc(selAgent ? selAgent.id : "")}" class="btn primary sm" type="button" style="min-height:28px;padding:0 9px;font-size:12px">${svgIcon("plus", 13)} ${esc(tr("chatNewSession"))}</button>
          </div>
          <div class="sess-list">
            ${agentSessions.length ? agentSessions.map((s) => `
              <button class="sess-item ${s.id === state.activeSessionId ? "active" : ""}" data-select-session="${esc(s.id)}" type="button">
                <span style="min-width:0;overflow:hidden;text-overflow:ellipsis">${esc(sessionLabel(s))}</span>
              </button>
            `).join("") : `<div class="muted small" style="padding:10px">${tr("chatNoSessions")}</div>`}
          </div>
        </aside>

        <!-- RIGHT: CHAT -->
        <section class="chat-wrap">
          <div class="chat-head">
            <div style="min-width:0;margin-right:auto">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <h2>${esc(selAgent ? selAgent.name : "Chat")}</h2>
                ${selAgent ? `<span class="chip t-mute mono" style="font-size:11.5px">${esc(selAgent.model)}</span>` : ""}
              </div>
              <p class="muted small">${esc(selAgent && selAgent.description ? selAgent.description.slice(0, 90) : "")}</p>
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
              ${renderInlineEffortSelect(selAgent)}
              ${selAgent && selAgent.hasDashboard ? `<button class="btn primary sm" data-open-agent-dash="${esc(selAgent.id)}" type="button">${svgIcon("bolt", 14)} Dashboard</button>` : ""}
              ${selAgent ? `<button class="btn sm" data-inspect-agent="${esc(selAgent.id)}" type="button">${svgIcon("sliders", 14)} ${esc(tr("edit"))}</button>` : ""}
            </div>
          </div>
          <div id="chat-scroll" class="chat-scroll">
            <div class="chat-feed">
              ${state.chatMessages.length ? renderChatFeedMessages(selAgent ? selAgent.name : "Agent", selAgent) : `<div class="empty-state" style="margin-top:24px"><p class="muted">${esc(tr("chatEmptySession"))}</p></div>`}
            </div>
          </div>
          <div class="chat-composer">
            ${selAgent ? chatModeHtml(selAgent.id) : ""}
            <form id="chat-form" data-target-agent="${esc(selAgent ? selAgent.id : "")}" class="composer-box">
              <textarea id="chat-input" rows="1" placeholder="${esc(tr("chatPlaceholder"))}"></textarea>
              <button class="btn primary icon" type="submit" aria-label="${esc(tr("send"))}" style="border-radius:50%">${svgIcon("send", 18)}</button>
            </form>
            <div class="composer-hint"><span>${esc(tr("chatEnterHint"))}</span><span>${renderProviderQuotaPills()}</span></div>
          </div>
        </section>
      </div>
    `;
  }

  // 3. WORLD: organization, its agents, the rooms between them and what can start work
  const WORLD = { cardW: 188, cardH: 64, gapX: 14, gapY: 24, pad: 14, folderHead: 32, orgHead: 62, chipRow: 40 };
  const AUTOMATIONS = [
    { key: "auto:schedules", get title() { return tr("autoSchedules"); }, icon: "bolt", list: () => state.scheduledTasks,
      get what() { return tr("autoSchedulesWhat"); } },
    { key: "auto:webhooks", get title() { return tr("autoWebhooks"); }, icon: "link", list: () => state.webhooks,
      get what() { return tr("autoWebhooksWhat"); } },
    { key: "auto:mail", get title() { return tr("worldMailImap"); }, icon: "send", list: () => state.mailRules,
      get what() { return tr("autoMailWhat"); } },
    { key: "auto:telegram", title: "Telegram", icon: "chat",
      // A bot feeds a session, so the agent it can start is the session's agent.
      list: () => state.telegramChannels.map((c) => ({ ...c, agent_id: (state.sessions.find((s) => s.id === c.session_id) || {}).agent_id })),
      get what() { return tr("autoTelegramWhat"); } }
  ];

  const agentName = (id) => (state.agents.find((a) => a.id === id) || {}).name || tr("unknownAgent");
  // The server records a user id; only administrators have the list which names other people.
  function personName(id) {
    if (!/^[0-9a-f]{8}-[0-9a-f-]{27}$/i.test(String(id))) return id || "";
    if (state.actor && state.actor.user_id === id && state.userName) return state.userName;
    return (state.users.find((u) => (u.id || u.user_id) === id) || {}).username || tr("otherUser");
  }
  const roomName = (id) => {
    const room = state.rooms.find((r) => r.id === id);
    if (!room) return "—";
    return room.kind === "organization" ? tr("worldOrgRoom") : room.name;
  };
  function authorName(message) {
    const author = (message && message.author) || {};
    if (author.kind === "agent") return agentName(author.agent_id);
    if (author.kind === "mail") return tr("authorMail");
    if (author.kind === "webhook") return tr("authorWebhook");
    if (author.kind === "bridge") return tr("authorBridge");
    if (author.kind !== "human") return tr("authorUnknown");
    if (state.actor && author.user_id === state.actor.user_id) return state.userName || tr("authorSelf");
    // Only administrators receive the user list.
    const user = (state.users || []).find((u) => u.id === author.user_id);
    return user ? user.username : tr("authorOther");
  }
  const shortTime = (unix) => (unix ? new Date(unix * 1000).toLocaleString([], { day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" }) : "—");
  function everyText(seconds) {
    const s = Number(seconds || 0);
    if (s >= 86400 && s % 86400 === 0) return tr("everyDays", { n: s / 86400 });
    if (s >= 3600 && s % 3600 === 0) return tr("everyHours", { n: s / 3600 });
    if (s >= 60 && s % 60 === 0) return tr("everyMinutes", { n: s / 60 });
    return tr("everySeconds", { n: s });
  }

  // Wake-up triggers posted by the server are not conversation.
  const TRIGGER_MESSAGE = /^\s*\{\s*"kind"\s*:\s*"(?:proactive_check|scheduled_organization_collaboration)"\s*\}\s*$/;
  const visibleMessages = (page) => (page && Array.isArray(page.messages) ? page.messages : []).filter((m) => !TRIGGER_MESSAGE.test(m.content));

  const PROACT_INTERVALS = { low: 14400, medium: 3600, high: 900 };
  const PROACT_CHOICES = [600, 900, 1800, 3600, 7200, 14400, 28800, 43200, 86400];
  const proactIntervalText = (s) => (s % 3600 === 0 ? `${s / 3600} h` : s % 60 === 0 ? `${s / 60} min` : `${s} s`);
  const isDefaultProactText = (text) => !text.trim() || ["sl", "en"].some((lang) => Object.keys(PROACT_INTERVALS).some((level) => T[lang][`proactDefault_${level}`] === text));

  function proactivityFormHtml(agent) {
    const admin = state.actor && (state.actor.role === "owner" || state.actor.role === "admin");
    if (!admin || !state.proactivity) return "";
    const row = state.proactivity[agent.id];
    const level = row && row.enabled ? row.level : "off";
    const interval = (row && row.interval_seconds) || PROACT_INTERVALS.medium;
    const choices = PROACT_CHOICES.includes(interval) ? PROACT_CHOICES : [...PROACT_CHOICES, interval].sort((a, b) => a - b);
    const status = !row ? tr("proactStateOff") : row.enabled ? tr("proactStateOn", { when: shortTime(row.next_run_at) }) : tr("proactStateStopped");
    return `
      <form id="proactivity-form" data-agent-id="${esc(agent.id)}" style="display:flex;flex-direction:column;gap:8px;padding-top:8px;border-top:1px solid var(--border-soft)">
        <span class="eyebrow">${esc(tr("proactTitle"))}</span>
        <p class="muted small" style="margin:0">${esc(status)}</p>
        ${agent.description ? "" : `<p class="muted small" style="margin:0">${esc(tr("proactNeedsDesc"))}</p>`}
        <label class="eyebrow" for="proact-level">${esc(tr("proactLevel"))}</label>
        <select id="proact-level" class="input">
          ${["off", "low", "medium", "high"].map((lv) => `<option value="${lv}" ${lv === level ? "selected" : ""}>${esc(tr(`proact_${lv}`))}</option>`).join("")}
        </select>
        <p id="proact-hint" class="muted small" style="margin:0">${esc(tr(`proactHint_${level}`))}</p>
        <p class="muted small" style="margin:0">${esc(tr("proactRoomHint"))}</p>
        <div id="proact-fields" style="display:flex;flex-direction:column;gap:8px" ${level === "off" ? "hidden" : ""}>
          <label class="eyebrow" for="proact-interval">${esc(tr("proactInterval"))}</label>
          <select id="proact-interval" class="input">
            ${choices.map((s) => `<option value="${esc(s)}" ${s === interval ? "selected" : ""}>${esc(proactIntervalText(s))}</option>`).join("")}
          </select>
          <label class="eyebrow" for="proact-text">${esc(tr("proactText"))}</label>
          <textarea id="proact-text" class="input" rows="7">${esc((row && row.instructions) || "")}</textarea>
          <button class="btn ghost sm" data-proact-restore type="button">${esc(tr("proactRestore"))}</button>
          <label style="display:flex;align-items:flex-start;gap:6px;font-size:12px;margin-top:6px"><input type="checkbox" id="proact-consent" ${row && row.enabled ? "checked" : ""}> <span>${esc(tr("proactConsent"))}</span></label>
        </div>
        <button class="btn primary sm" type="submit">${esc(tr("proactSave"))}</button>
      </form>`;
  }

  function webAccessHtml(agent) {
    const admin = state.actor && (state.actor.role === "owner" || state.actor.role === "admin");
    if (!admin) return "";
    const off = state.webOff.includes(agent.id);
    const row = (attr, label, checked, disabled, hint) => `
      <div class="switch-row">
        <label><span>${esc(tr(label))}</span><input type="checkbox" role="switch" ${attr}="${esc(agent.id)}" ${checked ? "checked" : ""} ${disabled ? "disabled" : ""}></label>
        <p class="muted small">${esc(tr(hint))}</p>
      </div>`;
    const hasVault = ((state.vaultsState && state.vaultsState.vaults) || []).some((v) => vaultReaders(v).some((a) => a.id === agent.id));
    // Older servers do not report page reading, so there is nothing truthful to show.
    return row("data-agent-web", "webAccess", !off, false, "webAccessHint")
      + (state.webFetchOn ? row("data-agent-web-fetch", "webFetch", !off && state.webFetchOn.includes(agent.id), off, hasVault ? "webFetchVaultHint" : "webFetchHint") : "");
  }

  function syncProactivityFields() {
    const level = document.getElementById("proact-level").value;
    document.getElementById("proact-fields").hidden = level === "off";
    document.getElementById("proact-hint").textContent = tr(`proactHint_${level}`);
  }

  async function loadWorldData() {
    const token = state.token, org = state.orgId;
    if (!token || !org || state.worldLoading || Date.now() - state.worldLoadedAt < 15000) return;
    state.worldLoading = true;
    try {
      // shortcut: one request per room; add a bulk feed endpoint when organizations reach hundreds of rooms.
      const rooms = state.rooms;
      const [policy, ...pages] = await Promise.all([
        safeGet(`/v1/orgs/${org}/collaboration/proactive-policy`, null),
        ...rooms.map((r) => safeGet(`/v1/orgs/${org}/collaboration/rooms/${r.id}/messages?limit=20`, { messages: [] }))
      ]);
      if (token !== state.token || org !== state.orgId) return;
      state.proactivePolicy = policy;
      state.worldFeed = {};
      rooms.forEach((r, i) => { state.worldFeed[r.id] = visibleMessages(pages[i]); });
      state.worldLoadedAt = Date.now();
      if (state.view === "world") render();
    } finally {
      state.worldLoading = false;
    }
  }

  function agentHealth(agent) {
    const activity = state.agentActivity[agent.id];
    if (activity && activity.state === "working") return { tone: "t-info", label: tr("lzWorking"), icon: "bolt" };
    if (!(agent.status === "ready" || agent.status === "active")) return { tone: "t-warn", label: fmtProfileStatus(agent.status).label, icon: "shield" };
    const latest = state.tasks.find((t) => t.agentId === agent.id);
    if (latest && latest.state === "failed") return { tone: "t-bad", label: tr("rmLastFailed"), icon: "x" };
    if (latest && latest.state === "awaiting_approval") return { tone: "t-warn", label: tr("awaiting"), icon: "tasks" };
    return { tone: "t-ok", label: tr("stReady"), icon: "check" };
  }

  function deskForAgent(agentId, deptId) {
    const nodeId = state.deskAssignments[`agent:${agentId}`] || (deptId ? state.deskAssignments[`dept:${deptId}`] : null);
    const node = nodeId ? state.remoteNodes.find((n) => n.id === nodeId) : null;
    return node ? node.label : "";
  }

  // MANUAL ARRANGEMENT: every card keeps an offset from its automatic place, per organization.
  const worldStorageKey = () => `botbook.worldPos.${state.orgId || "local"}`;
  function worldPositions() {
    if (state.worldPosKey !== worldStorageKey()) {
      state.worldPosKey = worldStorageKey();
      state.worldPos = {};
      try {
        const saved = JSON.parse(localStorage.getItem(state.worldPosKey) || "{}");
        for (const [key, v] of Object.entries(saved || {})) {
          if (v && Number.isFinite(v.dx) && Number.isFinite(v.dy)) state.worldPos[key] = { dx: v.dx, dy: v.dy };
        }
      } catch (_) { /* a damaged entry only loses the arrangement */ }
    }
    return state.worldPos;
  }
  function saveWorldPositions() {
    try { localStorage.setItem(worldStorageKey(), JSON.stringify(worldPositions())); } catch (_) {}
  }

  // Automatic places: folders in rows of three, room chips in a band above them. Offsets are added
  // afterwards and the folder, organization and canvas boxes grow around whatever they contain.
  function worldLayout() {
    const W = WORLD;
    const positions = worldPositions();
    const offset = (key) => positions[key] || { dx: 0, dy: 0 };
    const moved = (x, y, ...keys) => keys.reduce((p, key) => ({ x: p.x + offset(key).dx, y: p.y + offset(key).dy }), { x, y });
    const inside = (p) => ({ x: Math.max(24, p.x), y: Math.max(24 + W.orgHead, p.y) });
    const grouped = new Set();
    const groups = state.departments.map((d) => {
      const agents = state.agents.filter((a) => (d.agents || []).includes(a.id));
      agents.forEach((a) => grouped.add(a.id));
      return { id: d.id, name: d.name, agents };
    });
    const loose = state.agents.filter((a) => !grouped.has(a.id));
    // Agents without a department stand on the canvas itself, with no folder around them.
    if (loose.length || !groups.length) groups.push({ id: null, agents: loose });
    const rooms = state.rooms.filter((r) => r.kind !== "organization");
    const orgX = 24, orgY = 24;
    const chipsPerRow = 3;
    const chipRows = Math.min(3, rooms.length);
    const band = rooms.length ? chipRows * W.chipRow + 24 : 0;
    const folders = [];
    let x = orgX + W.pad, y = orgY + W.orgHead + band, rowHeight = 0, right = x;
    groups.forEach((group, index) => {
      // Departments are narrow folders; agents without one spread out beside them.
      const columns = groups.length === 1 || !group.id ? Math.min(3, Math.max(1, group.agents.length)) : 1;
      const rows = Math.max(1, Math.ceil(group.agents.length / columns));
      const w = columns * (W.cardW + W.gapX) - W.gapX + W.pad * 2;
      const h = W.folderHead + rows * (W.cardH + W.gapY) + W.pad / 2;
      if (index && index % 3 === 0) { x = orgX + W.pad; y += rowHeight + W.pad; rowHeight = 0; }
      const folderKey = `dept:${group.id || "none"}`;
      const bots = group.agents.map((agent, i) => ({
        agent, deptId: group.id,
        ...inside(moved(x + W.pad + (i % columns) * (W.cardW + W.gapX), y + W.folderHead + Math.floor(i / columns) * (W.cardH + W.gapY), folderKey, `agent:${agent.id}`))
      }));
      let box;
      if (bots.length) {
        const left = Math.min(...bots.map((b) => b.x)) - W.pad;
        const top = Math.min(...bots.map((b) => b.y)) - W.folderHead;
        box = { x: left, y: top, w: Math.max(...bots.map((b) => b.x)) + W.cardW + W.pad - left, h: Math.max(...bots.map((b) => b.y)) + W.cardH + W.gapY - top };
      } else {
        box = { ...moved(x, y, folderKey), w, h };
      }
      folders.push({ id: group.id, key: folderKey, name: group.name, ...box, bots });
      rowHeight = Math.max(rowHeight, h);
      x += w + W.pad;
      right = Math.max(right, x);
    });
    const bots = folders.flatMap((f) => f.bots);
    const baseW = Math.max(right - orgX, 640);
    const slot = baseW / chipsPerRow;
    const placed = [];
    const chips = rooms.map((room, i) => {
      const members = bots.filter((b) => (room.members || []).includes(b.agent.id));
      // A room sits above the middle of its members, in the first row where it covers no other room.
      let centre = members.length ? members.reduce((sum, b) => sum + b.x + W.cardW / 2, 0) / members.length
        : orgX + slot * (i % chipsPerRow) + slot / 2;
      const half = 36 + String(room.name || "").length * 4;
      const clash = (row) => placed.find((p) => p.row === row && Math.abs(p.centre - centre) < p.half + half + 8);
      let row = 0;
      while (row < chipRows - 1 && clash(row)) row += 1;
      for (let other = clash(row); other; other = clash(row)) centre = other.centre + other.half + half + 12;
      placed.push({ row, centre, half });
      const place = moved(centre, orgY + W.orgHead + row * W.chipRow + 14, `room:${room.id}`);
      return { room, members, x: Math.max(100, place.x), y: Math.max(24 + W.orgHead - 16, place.y) };
    });
    const xs = [orgX + baseW, ...folders.map((f) => f.x + f.w + W.pad), ...chips.map((c) => c.x + 110)];
    const ys = [...folders.map((f) => f.y + f.h + W.pad), ...chips.map((c) => c.y + 60)];
    const left = Math.max(8, Math.min(orgX, ...folders.map((f) => f.x - W.pad), ...chips.map((c) => c.x - 110)));
    const top = Math.max(8, Math.min(orgY, ...folders.map((f) => f.y - W.orgHead), ...chips.map((c) => c.y - W.orgHead + 16)));
    const org = { x: left, y: top, w: Math.max(...xs) - left, h: Math.max(...ys) - top };
    const vaultY = org.y + org.h + 56;
    const vaultList = (state.vaultsState && state.vaultsState.vaults) || [];
    // Without a vault one placeholder card shows where Obsidian connects.
    const vaults = (vaultList.length ? vaultList : [null]).map((vault, i) => {
      const place = moved(orgX + (i % 4) * (W.cardW + W.gapX), vaultY + Math.floor(i / 4) * (W.cardH + W.gapY), vault ? `vault:${vault.id}` : "vault:none");
      return { vault, x: Math.max(8, place.x), y: Math.max(48, place.y) };
    });
    const entryY = vaultY + Math.ceil(vaults.length / 4) * (W.cardH + W.gapY) + 56;
    const entries = AUTOMATIONS.map((automation, i) => {
      const place = moved(orgX + i * (W.cardW + W.gapX), entryY, automation.key);
      return { automation, x: Math.max(8, place.x), y: Math.max(48, place.y) };
    });
    const bridges = state.bridges.map((bridge, i) => {
      const place = moved(org.x + org.w + 130, org.y + 40 + i * 96, `bridge:${bridge.id}`);
      return { bridge, x: Math.max(8, place.x), y: Math.max(8, place.y) };
    });
    const width = Math.max(org.x + org.w, ...vaults.map((v) => v.x + W.cardW), ...entries.map((e) => e.x + W.cardW), ...bridges.map((b) => b.x + W.cardW)) + 24;
    const height = Math.max(entryY + W.cardH, ...vaults.map((v) => v.y + W.cardH), ...entries.map((e) => e.y + W.cardH), ...bridges.map((b) => b.y + 80)) + 96;
    return { org, folders, bots, chips, vaults, entries, bridges, width, height };
  }

  // A curve between two boxes, leaving each from the side which faces the other.
  function worldLink(from, to) {
    const vertical = from.y + from.h <= to.y || to.y + to.h <= from.y;
    if (vertical) {
      const down = from.y < to.y;
      const x1 = from.x + from.w / 2, y1 = down ? from.y + from.h : from.y;
      const x2 = to.x + to.w / 2, y2 = down ? to.y : to.y + to.h;
      return `M ${x1} ${y1} C ${x1} ${(y1 + y2) / 2}, ${x2} ${(y1 + y2) / 2}, ${x2} ${y2}`;
    }
    const rightward = from.x < to.x;
    const x1 = rightward ? from.x + from.w : from.x, y1 = from.y + from.h / 2;
    const x2 = rightward ? to.x : to.x + to.w, y2 = to.y + to.h / 2;
    return `M ${x1} ${y1} C ${(x1 + x2) / 2} ${y1}, ${(x1 + x2) / 2} ${y2}, ${x2} ${y2}`;
  }

  // Everyone who reads a vault: assigned agents and the members of assigned departments.
  function vaultReaders(vault) {
    const ids = new Set(vault.assigned_agent_ids || []);
    for (const d of state.departments) if ((vault.assigned_department_ids || []).includes(d.id)) (d.agents || []).forEach((id) => ids.add(id));
    return state.agents.filter((a) => ids.has(a.id));
  }

  function renderVaultInspector(vault) {
    const readers = vaultReaders(vault);
    const departments = state.departments.filter((d) => (vault.assigned_department_ids || []).includes(d.id));
    return `
      <div><span class="muted small">Obsidian vault</span><h2>${esc(vault.name)}</h2>
        <span class="chip ${vault.access_mode === "read_only" ? "t-warn" : "t-ok"}">${esc(tr(vault.access_mode === "read_only" ? "vaultRead" : "vaultWrite"))}</span></div>
      ${vault.description ? `<p>${esc(vault.description)}</p>` : ""}
      <p class="mono muted" style="overflow-wrap:anywhere">${esc(vault.path)}</p>
      <div style="display:flex;flex-direction:column;gap:8px">
        <h3>${esc(tr("vaultWho"))}</h3>
        ${departments.map((d) => `<button class="btn sm" data-world-node="dept:${esc(d.id)}" type="button">${svgIcon("net", 14)} ${esc(d.name)}</button>`).join("")}
        ${readers.map((a) => `<button class="btn sm" data-world-node="agent:${esc(a.id)}" type="button">${esc(a.name)}</button>`).join("")}
        ${readers.length || departments.length ? "" : `<p class="muted small">${esc(tr("vaultNobody"))}</p>`}
      </div>
      <button class="btn primary sm" data-edit-vault="${esc(vault.id)}" type="button">${esc(tr("vaultEdit"))}</button>
      <button class="btn sm" data-nav="vaults" type="button">${esc(tr("vaultOpen"))}</button>
      ${backToOverview()}`;
  }

  function worldAttention() {
    const items = [];
    for (const t of state.tasks.filter((x) => x.state === "awaiting_approval").slice(0, 3)) {
      items.push({ tone: "t-warn", icon: "tasks", title: tr("rmTaskWaits"), text: t.agent, nav: "tasks" });
    }
    const seen = new Set();
    for (const t of state.tasks) {
      if (!t.agentId || seen.has(t.agentId)) continue;
      seen.add(t.agentId);
      if (t.state === "failed") items.push({ tone: "t-bad", icon: "x", title: tr("lastTaskFailed", { agent: t.agent }), text: serverText(t.error || ""), node: `agent:${t.agentId}` });
    }
    for (const p of state.profiles) {
      const report = state.limits[p.id] && state.limits[p.id].report;
      if ((report && report.state === "login_required") || p.status === "login_required" || p.status === "provider_login_required") {
        items.push({ tone: "t-warn", icon: "shield", title: tr("lxNeedsLogin", { name: p.name }), text: tr("lxAgentsBlocked"), nav: "profiles" });
      } else if (report && report.windows.some((w) => w.used_percent >= 85)) {
        items.push({ tone: "t-warn", icon: "bars", title: tr("ixNearLimit", { name: p.name }), text: report.windows.map((w) => `${limitWindowLabel(w)} ${w.used_percent} %`).join(" · "), nav: "usage" });
      }
    }
    return items.slice(0, 8);
  }

  const backToOverview = () => `<button class="btn ghost sm" data-world-node="" type="button" style="align-self:flex-start">${esc(tr("lyBack"))}</button>`;
  const rows = (pairs) => `<div class="card" style="padding:4px 14px">${pairs.map(([k, v]) => `<div class="kv"><span class="muted">${esc(k)}</span><span style="text-align:right;overflow-wrap:anywhere">${esc(v)}</span></div>`).join("")}</div>`;

  function roomMessageList(messages) {
    if (!messages.length) return `<p class="muted small">${esc(tr("wiRoomEmpty"))}</p>`;
    return messages.slice(-12).map((m) => `
      <div class="w-msg">
        <span class="avatar" style="width:28px;height:28px;font-size:12px;background:var(--primary-soft);color:var(--primary-ink)">${esc(authorName(m).slice(0, 1).toUpperCase())}</span>
        <div class="w-bubble">
          <div style="display:flex;justify-content:space-between;gap:8px;font-size:12px"><b>${esc(authorName(m))}</b><span class="muted">${esc(shortTime(m.created_at))}</span></div>
          <div style="white-space:pre-wrap;overflow-wrap:anywhere">${esc(String(m.content || "").slice(0, 600))}</div>
        </div>
      </div>`).join("");
  }

  function renderOverviewInspector() {
    const attention = worldAttention();
    const feed = Object.entries(state.worldFeed || {})
      .flatMap(([roomId, messages]) => messages.map((m) => ({ roomId, m })))
      .sort((a, b) => (b.m.created_at || 0) - (a.m.created_at || 0)).slice(0, 6);
    return `
      <div><h2>${esc(tr("worldWhatsUp"))}</h2><p class="muted small">${esc(tr("worldPickHint"))}</p></div>
      <div style="display:flex;flex-direction:column;gap:8px">
        <h3>${esc(tr("lzNeedsAttention"))}</h3>
        ${attention.length ? attention.map((a) => `
          <button class="w-alert" ${a.node ? `data-world-node="${esc(a.node)}"` : `data-nav="${esc(a.nav)}"`} type="button">
            <span class="${a.tone}" style="display:inline-flex;padding:6px;border-radius:10px">${svgIcon(a.icon, 16)}</span>
            <span style="min-width:0"><b style="display:block">${esc(a.title)}</b><span class="muted small">${esc(a.text)}</span></span>
          </button>`).join("") : `<p class="muted small">${esc(tr("worldNothingWaits"))}</p>`}
      </div>
      <div style="display:flex;flex-direction:column;gap:10px">
        <h3>${esc(tr("lyRecentChats"))}</h3>
        ${feed.length ? feed.map(({ roomId, m }) => `
          <button class="w-msg" data-world-node="room:${esc(roomId)}" type="button">
            <span class="avatar" style="width:28px;height:28px;font-size:12px;background:var(--primary-soft);color:var(--primary-ink)">${esc(authorName(m).slice(0, 1).toUpperCase())}</span>
            <span class="w-bubble">
              <span style="display:flex;justify-content:space-between;gap:8px;font-size:12px"><span><b>${esc(authorName(m))}</b> <span class="muted">· ${esc(roomName(roomId))}</span></span><span class="muted">${esc(shortTime(m.created_at))}</span></span>
              <span style="display:block">${esc(String(m.content || "").slice(0, 160))}</span>
            </span>
          </button>`).join("") : `<p class="muted small">${esc(tr("worldNoRoomChats"))}</p>`}
      </div>`;
  }

  function renderAutomationInspector(automation) {
    const list = automation.list();
    const active = list.filter((x) => x.enabled).length;
    const entry = (item) => {
      if (automation.key === "auto:schedules") {
        return `<div style="display:flex;flex-direction:column;gap:6px">
          ${state.proactivity && state.proactivity[item.agent_id] && state.proactivity[item.agent_id].instructions === item.prompt ? `<span class="chip t-info" style="align-self:flex-start">${esc(tr("proactScheduleTag"))}</span>` : ""}
          <p style="margin:0;white-space:pre-wrap">${esc(String(item.prompt || "").slice(0, 300))}</p>
          ${rows([["Agent", agentName(item.agent_id)], [tr("worldRoom"), roomName(item.room_id)], [tr("worldRepeat"), everyText(item.interval_seconds)], [tr("worldMaxPerHour"), item.max_runs_per_hour], [tr("worldNextRun"), item.enabled ? shortTime(item.next_run_at) : tr("wiDisabledWord")]])}
          <button class="btn sm" data-toggle-sched="${esc(item.id)}" data-sched-next="${item.enabled ? "0" : "1"}" type="button" style="align-self:flex-start">${item.enabled ? tr("worldSchedOff") : tr("worldSchedOn")}</button>
        </div>`;
      }
      const pairs = [];
      if (item.mailbox) pairs.push([tr("lzMailbox"), tr("lzMailboxOn", { mailbox: item.mailbox, host: item.host })]);
      if (item.agent_id) pairs.push(["Agent", agentName(item.agent_id)]);
      if (item.room_id) pairs.push([tr("worldRoom"), roomName(item.room_id)]);
      pairs.push([tr("wiState"), tr(item.enabled ? "wiEnabledWord" : "wiDisabledWord")]);
      return `<div style="display:flex;flex-direction:column;gap:6px"><b>${esc(item.name || item.mailbox || String(item.id).slice(0, 8))}</b>${rows(pairs)}</div>`;
    };
    return `
      <div><span class="muted small">${esc(tr("worldTrigger"))}</span><h2>${esc(automation.title)}</h2>
        <span class="chip ${active ? "t-ok" : "t-mute"}">${list.length ? tr("wiOfEnabled", { active, total: list.length }) : tr("wiNotConfigured")}</span></div>
      <p>${esc(automation.what)}</p>
      ${list.length ? list.map(entry).join("") : `<p class="muted small">${esc(tr("worldTriggerIdle"))}</p>`}
      <button class="btn sm" data-nav="integrations" type="button" style="align-self:flex-start">${esc(tr("worldOpenIntegrations"))}</button>
      ${backToOverview()}`;
  }

  function renderRoomInspector(room) {
    const members = room.kind === "organization" ? state.agents.map((a) => a.id) : room.members || [];
    return `
      <div><span class="muted small">${esc(tr("worldRoom"))}</span><h2>${esc(roomName(room.id))}</h2><p class="muted small">${esc(members.map(agentName).join(", ") || tr("worldNoMembers"))}</p></div>
      <div style="display:flex;flex-direction:column;gap:10px">${roomMessageList((state.worldFeed || {})[room.id] || [])}</div>
      ${canWriteRoom() ? `<form id="room-msg-form" data-room-id="${esc(room.id)}" style="display:flex;flex-direction:column;gap:8px">
        <label class="small" for="room-msg-input">${esc(tr("worldMsgAsYou"))}</label>
        <textarea id="room-msg-input" class="input" rows="3" maxlength="8000"></textarea>
        <button class="btn primary sm" type="submit" style="align-self:flex-end">${esc(tr("send"))}</button>
        <p class="muted small">${esc(tr("worldMsgNote"))}</p>
      </form>` : ""}
      ${backToOverview()}`;
  }

  function renderPolicyInspector() {
    const policy = state.proactivePolicy;
    return `
      <div><span class="muted small">${esc(tr("lyAutoCollab"))}</span><h2>${esc(state.orgName)}</h2>
        <span class="chip ${policy && policy.enabled ? "t-ok" : "t-mute"}">${policy ? (policy.enabled ? tr("worldOnCap") : tr("worldOffCap")) : tr("worldUnknown")}</span></div>
      <p>${esc(tr("worldLoopText"))}</p>
      ${policy ? rows([[tr("worldPolCheck"), everyText(policy.interval_seconds)], [tr("worldPolBudget"), `${policy.min_budget_percent} %`], [tr("worldPolTurns"), policy.max_turns], [tr("worldPolCooldown"), `${policy.cooldown_seconds} s`], [tr("worldPolTasks"), policy.max_tasks_per_hour], [tr("worldPolQuota"), policy.allow_unknown_subscription_quota ? tr("worldAllowed") : tr("worldNotAllowed")]]) : `<p class="muted small">${esc(tr("worldPolicyAdmin"))}</p>`}
      ${backToOverview()}`;
  }

  function worldLayerHtml(layout, sel) {
    const W = WORLD;
    const busy = new Set(state.tasks.filter((t) => t.state === "running").map((t) => t.agentId));
    const card = (b) => ({ x: b.x, y: b.y, w: W.cardW, h: W.cardH });
    const line = (from, to, cls, live, id) => `<path id="${id}" class="${cls}" d="${worldLink(from, to)}"/>${live && !state.noAnim ? `<circle r="4.5" class="comm-pkt"><animateMotion dur="2.2s" repeatCount="indefinite"><mpath href="#${id}"/></animateMotion></circle>` : ""}`;
    const roomLines = layout.chips.flatMap((chip, i) => chip.members.map((b, j) => line({ x: chip.x - 50, y: chip.y, w: 100, h: 28 }, card(b), sel === `room:${chip.room.id}` || sel === `agent:${b.agent.id}` ? "w-line sel" : "w-line", busy.has(b.agent.id), `w-room-${i}-${j}`))).join("");
    const bridgeLines = layout.bridges.map((b, i) => line({ x: layout.org.x + 10, y: layout.org.y + 8, w: 232, h: 44 }, { x: b.x, y: b.y, w: W.cardW, h: 72 }, "w-line bridge", false, `w-bridge-${i}`)).join("");
    const entryLines = layout.entries.flatMap((e, i) => e.automation.list().filter((x) => x.enabled && x.agent_id).map((x, j) => {
      const bot = layout.bots.find((b) => b.agent.id === x.agent_id);
      return bot ? line(card(e), card(bot), "w-line trigger", false, `w-entry-${i}-${j}`) : "";
    })).join("");
    const vaultLines = layout.vaults.filter((v) => v.vault).flatMap((v, i) => {
      const picked = sel === `vault:${v.vault.id}`;
      const targets = [
        ...layout.bots.filter((b) => (v.vault.assigned_agent_ids || []).includes(b.agent.id)).map((b) => ({ box: card(b), node: `agent:${b.agent.id}` })),
        ...layout.folders.filter((f) => f.id && (v.vault.assigned_department_ids || []).includes(f.id)).map((f) => ({ box: f, node: `dept:${f.id}` }))
      ];
      return targets.map((t, j) => line(card(v), t.box, picked || sel === t.node ? "w-line vault sel" : "w-line vault", false, `w-vault-${i}-${j}`));
    }).join("");
    const orgRoom = state.rooms.find((r) => r.kind === "organization");
    const policy = state.proactivePolicy;
    const at = (x, y, w, h) => `left:${x}px;top:${y}px;${w ? `width:${w}px;` : ""}${h ? `height:${h}px;` : ""}`;
    const chipButton = (node, style, icon, label, extra = "", drag = "") => `<button class="w-chip ${sel === node ? "sel" : ""}" data-world-node="${esc(node)}" ${drag ? `data-drag="${esc(drag)}"` : ""} type="button" style="${style}">${svgIcon(icon, 14)}<span>${esc(label)}</span>${extra}</button>`;
    const count = (id) => { const n = ((state.worldFeed || {})[id] || []).length; return n ? `<span class="chip t-info" style="padding:0 7px">${n}</span>` : ""; };
    return `
              ${layout.folders.filter((f) => f.id).map((f) => `<div class="w-folder" style="${at(f.x, f.y, f.w, f.h)}"></div>
                <button class="w-folder-name" data-world-node="dept:${esc(f.id)}" data-drag="${esc(f.key)}" type="button" style="${at(f.x + 10, f.y + 4)}">${esc(f.name)} <span class="muted">${f.bots.length}</span></button>`).join("")}
              <svg class="w-lines" width="${layout.width}" height="${layout.height}" aria-hidden="true">${roomLines}${bridgeLines}${vaultLines}${entryLines}</svg>
              <button class="w-org-name ${sel === "org:main" ? "sel" : ""}" data-world-node="org:main" type="button" style="${at(layout.org.x + 10, layout.org.y + 8)}"><span class="org-dot"></span><span><b>${esc(state.orgName)}</b><span class="muted small" style="display:block">${esc(tr("ixOrgCounts", { a: state.agents.length, d: state.departments.length }))}</span></span></button>
              <div class="w-org-chips" style="left:${layout.org.x + 250}px;top:${layout.org.y + 16}px;width:${layout.org.w - 262}px">
                ${orgRoom ? chipButton(`room:${orgRoom.id}`, "", "chat", tr("worldOrgRoom"), count(orgRoom.id)) : ""}
                ${chipButton("policy", "", "net", tr("worldLoopChip", { state: policy ? tr(policy.enabled ? "worldLoopOn" : "worldLoopOff") : "—" }))}
                ${chipButton("mach:vram", "", "cpu", tr("lyLocalModels"))}
              </div>
              ${layout.chips.map((c) => chipButton(`room:${c.room.id}`, `${at(c.x, c.y)}position:absolute;transform:translateX(-50%)`, "chat", c.room.name, count(c.room.id), `room:${c.room.id}`)).join("")}
              ${layout.bots.map(({ agent, deptId, x, y }) => {
                const health = agentHealth(agent);
                const desk = state.worldDesks ? deskForAgent(agent.id, deptId) : "";
                return `<button class="w-bot ${sel === `agent:${agent.id}` ? "sel" : ""} ${busy.has(agent.id) ? "busy" : ""}" data-world-node="agent:${esc(agent.id)}" data-drag="agent:${esc(agent.id)}" type="button" style="${at(x, y, W.cardW, W.cardH)}" aria-label="${esc(`Agent ${agent.name}, ${health.label}`)}" title="${esc(health.label)}">
                  <span class="avatar" style="background:${esc(agent.color)};color:#fff;width:34px;height:34px;font-size:14px">${esc(agent.name.slice(0, 1).toUpperCase())}</span>
                  <span style="min-width:0;flex:1"><span class="w-clip" style="font-weight:600">${esc(agent.name)}</span><span class="w-clip muted" style="font-size:12px">${esc(agent.description || agent.model)}</span></span>
                  <span class="w-health ${health.tone}">${svgIcon(health.icon, 14)}</span>
                  ${desk ? `<span class="w-desk">${esc(desk)}</span>` : ""}
                </button>`;
              }).join("")}
              <h3 style="position:absolute;${at(layout.org.x, layout.org.y + layout.org.h + 28)}">${esc(tr("vaultSection"))}</h3>
              ${layout.vaults.map(({ vault, x, y }) => `<button class="w-node w-vault ${vault ? "active" : "idle"} ${vault && sel === `vault:${vault.id}` ? "sel" : ""}" ${vault ? `data-world-node="vault:${esc(vault.id)}"` : `data-nav="vaults"`} data-drag="${vault ? `vault:${esc(vault.id)}` : "vault:none"}" type="button" style="${at(x, y, W.cardW, W.cardH)}">
                  <span class="avatar w-vault-icon">${svgIcon("book", 16)}</span>
                  <span style="min-width:0;flex:1"><span class="w-clip" style="font-weight:600">${esc(vault ? vault.name : tr("vaultAdd"))}</span><span class="w-clip muted" style="font-size:12px">${esc(vault ? `${vaultReaders(vault).length} ${tr("vaultWithAccess")} · ${tr(vault.access_mode === "read_only" ? "vaultRead" : "vaultWrite")}` : tr("vaultNone"))}</span></span>
                </button>`).join("")}
              <h3 style="position:absolute;${at(layout.org.x, layout.entries[0].y - 28)}">${esc(tr("worldEntryPoints"))}</h3>
              ${layout.entries.map(({ automation, x, y }) => {
                const list = automation.list();
                const active = list.filter((i) => i.enabled).length;
                return `<button class="w-node ${active ? "active" : "idle"} ${sel === automation.key ? "sel" : ""}" data-world-node="${automation.key}" data-drag="${automation.key}" type="button" style="${at(x, y, W.cardW, W.cardH)}">
                  <span class="avatar" style="background:#fff;border:1px solid var(--border);color:#3B4350;width:32px;height:32px">${svgIcon(automation.icon, 16)}</span>
                  <span style="min-width:0;flex:1"><span class="w-clip" style="font-weight:600">${esc(automation.title)}</span><span class="w-clip muted" style="font-size:12px">${list.length ? tr("wiOfEnabled", { active, total: list.length }) : tr("wiNotConfigured")}</span></span>
                </button>`;
              }).join("")}
              ${layout.bridges.map(({ bridge, x, y }) => `<button class="w-node ${bridge.enabled ? "active" : "idle"}" data-nav="integrations" data-drag="bridge:${esc(bridge.id)}" type="button" style="${at(x, y, W.cardW, 72)}">
                  <span style="min-width:0;flex:1"><span class="w-clip" style="font-weight:600">${esc(tr("wiOrgN", { id: String(bridge.destination_organization_id).slice(0, 8) }))}</span><span class="w-clip muted" style="font-size:12px">${esc(tr("wiBridgeState", { state: tr(bridge.enabled ? "wiActive" : "worldOffWord") }))}</span></span>
                </button>`).join("")}`;
  }

  // The server says whether it has a sandbox, and why not; an unread or refused answer claims nothing.
  function sandboxState() {
    const caps = state.runtimeCaps;
    if (!caps) return { chip: "t-warn", label: tr("sandboxUnknown"), detail: "—", note: tr("sandboxOffNote") };
    if (caps.sandbox_available) return { chip: "t-ok", label: tr("sandboxActive"), detail: "k3s Pod / Linux Landlock", note: tr("sandboxOnNote") };
    return { chip: "t-bad", label: tr("sandboxUnavailable"), detail: caps.unavailable_reason || "—", note: tr("sandboxOffNote") };
  }

  function viewWorld() {
    let sel = state.selectedWorldNode || "";
    if (sel.startsWith("agent:") && !state.agents.some((a) => a.id === sel.slice(6))) sel = "";
    const lmStatus = state.localModelsStatus;
    const lmModels = (lmStatus && Array.isArray(lmStatus.models)) ? lmStatus.models : [];
    loadWorldData();
    const layout = worldLayout();
    const W = WORLD;

    let inspectorHtml = "";
    if (sel.startsWith("agent:")) {
      const aid = sel.slice(6);
      const ag = state.agents.find((a) => a.id === aid);
      if (ag) {
        inspectorHtml = `
          <div style="display:flex;align-items:center;gap:12px">
            <span class="avatar" style="background:${esc(ag.color)};color:#fff;width:42px;height:42px;font-size:16px">${esc(ag.name.slice(0, 1))}</span>
            <div style="min-width:0"><h2>${esc(ag.name)}</h2><p class="muted small">${esc(state.orgName)}</p></div>
          </div>
          ${ag.description ? `<div class="agent-desc-text">${esc(ag.description)}</div>` : ""}
          <div class="kv"><span class="muted">${esc(tr("wiModel"))}</span><span class="mono" style="text-align:right;word-break:break-all">${esc(ag.model)}</span></div>
          ${(() => { const st = fmtProfileStatus(ag.status); return `<div class="kv"><span class="muted">${esc(tr("wiState"))}</span><span class="chip ${st.tone}">${esc(st.label)}</span></div>`; })()}
          ${ag.tps ? `<div class="kv"><span class="muted">${esc(tr("wiSpeed"))}</span><span class="num" style="font-weight:700;color:var(--ok-ink)">${ag.tps} tok/s</span></div>` : ""}
          ${state.profiles.length ? `
            <form id="rebind-form" data-agent-id="${esc(ag.id)}" data-desc-rev="${esc(ag.descriptionRevision || 0)}" style="display:flex;flex-direction:column;gap:8px;margin-top:4px">
              <label class="eyebrow" for="rebind-desc">${esc(tr("wiAgentDesc"))}</label>
              <textarea id="rebind-desc" class="input" rows="2" maxlength="1024" placeholder="${esc(tr("wiDescHint"))}">${esc(ag.description || "")}</textarea>
              <label class="eyebrow" for="rebind-profile">${esc(tr("wiProfile"))}</label>
              <select id="rebind-profile" class="input">
                ${state.profiles.map((p) => `<option value="${esc(p.id)}" ${p.id === ag.profileId ? "selected" : ""}>${esc(p.name)} (${esc(p.kind)})</option>`).join("")}
              </select>
              <label class="eyebrow" for="rebind-model-sel">${esc(tr("wiProviderModel"))}</label>
              <div id="rebind-model-wrap">${renderModelPickerHtml("rebind", ag.profileId, ag.customModel)}</div>
              <label class="eyebrow" for="rebind-effort">${esc(tr("chatEffortTitle"))}</label>
              <select id="rebind-effort" class="input">
                ${["low", "medium", "high", "max"].map((lv) => `<option value="${lv}" ${(state.agentEfforts[ag.id] || "medium") === lv ? "selected" : ""}>${lv === "low" ? tr("lxEffLow") : lv === "medium" ? tr("lxEffMed") : lv === "high" ? tr("lxEffHigh") : tr("lxEffMax")}</option>`).join("")}
              </select>
              <button class="btn primary sm" type="submit">${esc(tr("wiSaveAgent"))}</button>
            </form>
            <button class="btn sm" data-agent-backups="${esc(ag.id)}" type="button">${svgIcon("link", 14)} ${esc(tr("backupTitle"))}</button>
            <button class="btn sm" data-agent-history="${esc(ag.id)}" type="button">${svgIcon("book", 14)} ${esc(tr("historyDownload"))}</button>
            ${agentAccessHtml(ag.id)}
            ${ag.name === "lead" ? "" : `<button class="btn sm" data-agent-remove="${esc(ag.id)}" type="button" style="color:var(--bad-ink)">${esc(tr("removeAgent"))}</button>`}
          ` : ""}
          ${webAccessHtml(ag)}
          ${proactivityFormHtml(ag)}
          ${((state.vaultsState.vaults || []).length || (state.catalogItems || []).length) ? `
            <form id="agent-resources-form" data-agent-id="${esc(ag.id)}" style="display:flex;flex-direction:column;gap:8px;padding-top:8px;border-top:1px solid var(--border-soft)">
              ${(state.vaultsState.vaults || []).length ? `
                <div>
                  <span class="eyebrow">${esc(tr("wiAgentVaults"))}</span>
                  <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">
                    ${state.vaultsState.vaults.map((v) => `<label style="display:flex;align-items:center;gap:6px;font-size:12px"><input type="checkbox" id="ed-vault-${esc(ag.id)}-${esc(v.id)}" name="ed-vaults" value="${esc(v.id)}" ${(v.assigned_agent_ids || []).includes(ag.id) ? "checked" : ""}> ${esc(v.name)}</label>`).join("")}
                  </div>
                </div>
              ` : ""}
              ${(state.catalogItems || []).length ? `
                <div>
                  <span class="eyebrow">${esc(tr("wiSkillsPlugins"))}</span>
                  <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px;max-height:130px;overflow:auto">
                    ${state.catalogItems.map((it) => `<label style="display:flex;align-items:center;gap:6px;font-size:12px"><input type="checkbox" id="ed-catalog-${esc(ag.id)}-${esc(it.id)}" name="ed-catalog" value="${esc(it.id)}" ${(it.assigned_agent_ids || []).includes(ag.id) ? "checked" : ""}> ${esc(it.name)}</label>`).join("")}
                  </div>
                </div>
              ` : ""}
              <button class="btn sm" type="submit">${esc(tr("wiSaveVaults"))}</button>
            </form>
          ` : ""}
          <div>
            <label class="eyebrow" for="ins-ag-desk">${esc(tr("wiSandboxDesk"))}</label>
            <select id="ins-ag-desk" class="input" data-assign-desk="agent:${esc(ag.id)}">
              <option value="">${esc(tr("wiInherit"))}</option>
              ${state.remoteNodes.map((n) => `<option value="${esc(n.id)}" ${state.deskAssignments[`agent:${ag.id}`] === n.id ? "selected" : ""}>${esc(n.label)}</option>`).join("")}
            </select>
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;margin-top:4px">
            <button class="btn primary sm" data-open-agent-chat="${esc(ag.id)}" type="button">${svgIcon("chat", 14)} ${esc(tr("openChat"))}</button>
            <button class="btn sm" data-new-task-for="${esc(ag.id)}" type="button">${svgIcon("plus", 14)} ${esc(tr("newTaskBtn"))}</button>
            ${ag.hasDashboard ? `<button class="btn sm" data-open-agent-dash="${esc(ag.id)}" type="button">${svgIcon("bolt", 14)} Dashboard</button>` : ""}
          </div>
        `;
      }
    } else if (sel.startsWith("dept:")) {
      const did = sel.slice(5);
      const dept = state.departments.find((d) => d.id === did);
      if (dept) {
        const members = Array.isArray(dept.agents) ? dept.agents : [];
        inspectorHtml = `
          <div><span class="eyebrow">${esc(tr("wiDept"))}</span><h2>${esc(dept.name)}</h2></div>
          <p class="muted small">${esc(dept.description || tr("rmNoDesc"))}</p>
          <div class="kv"><span class="muted">${esc(tr("wiRevision"))}</span><b>${esc(dept.revision || 0)}</b></div>
          <div>
            <label class="eyebrow" for="ins-dp-desk">${esc(tr("wiDeptDesk"))}</label>
            <select id="ins-dp-desk" class="input" data-assign-desk="dept:${esc(dept.id)}">
              <option value="">${esc(tr("wiNoDesk"))}</option>
              ${state.remoteNodes.map((n) => `<option value="${esc(n.id)}" ${state.deskAssignments[`dept:${dept.id}`] === n.id ? "selected" : ""}>${esc(n.label)}</option>`).join("")}
            </select>
          </div>
          <form id="dept-members-form" data-dept-id="${esc(dept.id)}" data-dept-rev="${esc(dept.revision || 0)}" style="display:flex;flex-direction:column;gap:8px">
            <span class="eyebrow">${esc(tr("wiDeptAgents"))}</span>
            ${state.agents.map((a) => `
              <label style="display:flex;align-items:center;gap:8px;padding:6px 8px;border:1px solid var(--border-soft);border-radius:10px">
                <input type="checkbox" id="dept-agent-${esc(dept.id)}-${esc(a.id)}" name="dept_agent" value="${esc(a.id)}" ${members.includes(a.id) ? "checked" : ""}>
                <span><b>${esc(a.name)}</b> <span class="muted small">(${esc(a.model)})</span></span>
              </label>
            `).join("")}
            <button class="btn primary sm" type="submit">${esc(tr("wiSaveMembers"))}</button>
          </form>
        `;
      }
    } else if (sel.startsWith("node:")) {
      const nid = sel.slice(5);
      const nd = state.remoteNodes.find((n) => n.id === nid);
      if (nd) {
        inspectorHtml = `
          <div><span class="eyebrow">${esc(tr("wiMachine"))}</span><h2>${esc(nd.label || tr("wiMachineName"))}</h2></div>
          <div class="kv"><span class="muted">ID</span><span class="mono">${esc(nd.id)}</span></div>
          <div class="kv"><span class="muted">${esc(tr("wiState"))}</span><span class="chip ${nd.state === "approved" ? "t-ok" : "t-mute"}">${esc(nd.state || "approved")}</span></div>
          ${nd.state === "approved" ? `<button class="btn sm" data-revoke-node="${esc(nd.id)}" type="button">${esc(tr("wiRevokeMachine"))}</button>` : ""}
        `;
      }
    } else if (sel === "org:main") {
      inspectorHtml = `
        <div><span class="muted small">${esc(tr("seOrg"))}</span><h2>${esc(state.orgName)}</h2></div>
        <div><h3>${esc(tr("roomsPurpose"))}</h3><p>${esc(state.charter.purpose || tr("wiNotSet1"))}</p></div>
        <div><h3>${esc(tr("wiSharedInstr"))}</h3><p style="white-space:pre-wrap">${esc(state.charter.instructions || tr("wiNotSet2"))}</p><p class="muted small">${esc(tr("wiInstrNote"))}</p></div>
        <div><h3>${esc(tr("planAgentsWord"))} (${state.agents.length})</h3><div style="display:flex;gap:8px;flex-wrap:wrap">${state.agents.map((a) => `<button class="btn sm" data-world-node="agent:${esc(a.id)}" type="button">${esc(a.name)}</button>`).join("")}</div></div>
        ${rows([[tr("wiServer"), state.node.label || tr("wiPrimary")], [tr("wiDepts"), state.departments.length], [tr("wiRooms"), state.rooms.length]])}
        <button class="btn primary sm" data-nav="rooms" type="button" style="align-self:flex-start">${esc(tr("wiEditCharter"))}</button>
        ${backToOverview()}`;
    } else if (sel.startsWith("vault:")) {
      const vault = ((state.vaultsState && state.vaultsState.vaults) || []).find((v) => v.id === sel.slice(6));
      if (vault) inspectorHtml = renderVaultInspector(vault);
    } else if (sel.startsWith("auto:")) {
      const automation = AUTOMATIONS.find((a) => a.key === sel);
      if (automation) inspectorHtml = renderAutomationInspector(automation);
    } else if (sel.startsWith("room:")) {
      const room = state.rooms.find((r) => r.id === sel.slice(5));
      if (room) inspectorHtml = renderRoomInspector(room);
    } else if (sel === "policy") {
      inspectorHtml = renderPolicyInspector();
        } else if (sel.startsWith("mach:")) {
      const mk = sel.slice(5);
      if (mk === "vram") {
        inspectorHtml = `
          <div><span class="eyebrow">${esc(tr("wiGpu"))}</span><h2>${esc(tr("wiQwen"))}</h2></div>
          <p class="muted small">${esc(tr("lyAutoLoad"))}</p>
          ${state.presets.map((pr) => {
            const lm = lmModels.find((x) => x.id === pr.id);
            const canManage = Boolean(state.token && lmStatus && lmStatus.enabled);
            return `
              <div class="card" style="padding:12px;display:flex;flex-direction:column;gap:6px">
                <div style="display:flex;justify-content:space-between;gap:6px"><b>${esc(pr.display_name)}</b><span class="chip ${lm && lm.running ? "t-ok" : "t-mute"}">${lm && lm.running ? tr("wiInVram") : (lm && lm.installed ? tr("wiSleeping") : tr("wiNotInstalled"))}</span></div>
                <div style="display:flex;gap:6px;flex-wrap:wrap">
                  ${canManage && (!lm || !lm.installed) ? `<button class="btn sm" data-lm-action="install" data-lm-id="${esc(pr.id)}" type="button">${esc(tr("wiInstall"))}</button>` : ""}
                  ${canManage && lm && lm.installed && !lm.running ? `<button class="btn primary sm" data-lm-action="start" data-lm-id="${esc(pr.id)}" type="button">${esc(tr("wiStart"))}</button>` : ""}
                  ${canManage && lm && lm.running ? `<button class="btn sm" data-lm-action="stop" data-lm-id="${esc(pr.id)}" type="button">${esc(tr("wiStop"))}</button>` : ""}
                </div>
              </div>
            `;
          }).join("")}
          <button class="btn sm" data-nav="profiles" type="button">${esc(tr("wiOpenProfiles"))}</button>
        `;
      } else if (mk === "sandbox") {
        const sandbox = sandboxState();
        inspectorHtml = `
          <div><span class="eyebrow">${esc(tr("wiIsolation"))}</span><h2>${esc(tr("wiSandboxIso"))}</h2></div>
          <div class="kv"><span class="muted">${esc(tr("wiState"))}</span><span class="chip ${sandbox.chip}">${esc(sandbox.label)}</span></div>
          <div class="kv"><span class="muted">${esc(tr("wiKernel"))}</span><span class="mono">${esc(sandbox.detail)}</span></div>
          <p class="muted small">${esc(sandbox.note)}</p>
        `;
      } else {
        inspectorHtml = `
          <div><span class="eyebrow">${esc(tr("wiInfra"))}</span><h2>${esc(mk === "host" ? tr("wiPrimaryServer") : tr("wiRemoteDesktops"))}</h2></div>
          <div class="kv"><span class="muted">${esc(tr("seOrg"))}</span><b>${esc(state.orgName)}</b></div>
          <div class="kv"><span class="muted">${esc(tr("wiTasks"))}</span><b>${state.tasks.length}</b></div>
          <div class="kv"><span class="muted">${esc(tr("wiRemoteNodes"))}</span><b>${state.remoteNodes.length}</b></div>
          <button class="btn sm" data-nav="integrations" type="button">${esc(tr("wiOpenIntegrations"))}</button>
        `;
      }
    }
    if (inspectorHtml && (sel.startsWith("agent:") || sel.startsWith("dept:") || sel.startsWith("node:") || sel.startsWith("mach:"))) {
      if (sel.startsWith("agent:")) {
        const id = sel.slice(6);
        const triggers = AUTOMATIONS.flatMap((a) => a.list().filter((x) => x.agent_id === id).map((x) => ({ a, x })));
        inspectorHtml += `<div style="display:flex;flex-direction:column;gap:6px"><h3>${esc(tr("wiTriggers"))}</h3>
          ${triggers.length ? triggers.map(({ a, x }) => `<button class="w-alert" data-world-node="${a.key}" type="button">${svgIcon(a.icon, 16)}<span><b style="display:block">${esc(a.title)}</b><span class="muted small">${esc(tr(x.enabled ? "wiEnabledWord" : "wiDisabledWord"))}${x.room_id ? tr("wiInRoom", { name: esc(roomName(x.room_id)) }) : ""}</span></span></button>`).join("") : `<p class="muted small">${esc(tr("wiOnlyYou"))}</p>`}</div>`;
      }
      inspectorHtml += backToOverview();
    }

    const latest = Object.entries(state.worldFeed || {}).flatMap(([roomId, ms]) => ms.map((m) => ({ roomId, m }))).sort((a, b) => (b.m.created_at || 0) - (a.m.created_at || 0))[0];
    const running = state.tasks.find((t) => t.state === "running");

    return `
      <div class="world-layout">
        <div class="world-main">
          <div class="world-toolbar">
            <div style="margin-right:auto"><h1 style="font-size:20px">${esc(tr("worldTitle"))}</h1><p class="muted small">${esc(tr("ixWorldSub"))}</p></div>
            <button id="btn-new-agent" class="btn sm" type="button">${svgIcon("plus", 15)} Agent</button>
            <button id="btn-new-dept" class="btn sm" type="button">${svgIcon("plus", 15)} ${esc(tr("ixDept"))}</button>
            <button id="btn-new-room" class="btn sm" type="button">${svgIcon("plus", 15)} ${esc(tr("ixGroupRoom"))}</button>
            <button class="btn sm" data-nav="integrations" type="button">${svgIcon("link", 15)} ${esc(tr("worldLinkOrgs"))}</button>
            <label class="w-toggle"><input type="checkbox" id="chk-world-desks" data-world-desks ${state.worldDesks ? "checked" : ""}> ${esc(tr("lzDesktops"))}</label>
            <button class="btn ghost sm" data-world-arrange="reset" type="button" ${Object.keys(worldPositions()).length ? "" : "disabled"}>${esc(tr("worldResetLayout"))}</button>
          </div>
          <div id="world-viewport" class="world-viewport">
            ${running || latest ? `<div class="world-live-banner" aria-live="polite">
              <span class="live-dot ${running ? "ok" : ""}"></span>
              <div style="min-width:0;flex:1">
                <div style="font-size:12px;font-weight:700">${esc(running ? running.agent : `${authorName(latest.m)} · ${roomName(latest.roomId)}`)}</div>
                <div class="muted small" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(running ? tr("rmProcessing") : String(latest.m.content || "").slice(0, 120))}</div>
              </div>
              <span class="chip ${running ? "t-ok" : "t-mute"}">${running ? tr("rmLive") : tr("rmLast")}</span>
            </div>` : ""}
            <div id="world-pan-layer" class="world-pan-layer" data-width="${layout.width}" data-height="${layout.height}" style="width:${layout.width}px;height:${layout.height}px;transform:translate(${state.worldPanX}px,${state.worldPanY}px) scale(${state.worldZoom})">
              ${worldLayerHtml(layout, sel)}
            </div>
            <div class="world-zoom-bar">
              <button class="btn ghost sm" data-world-zoom="-0.15" type="button" aria-label="${esc(tr("worldZoomOut"))}">−</button>
              <span id="world-zoom-label" class="num small" style="min-width:44px;text-align:center;font-weight:700">${Math.round(state.worldZoom * 100)}%</span>
              <button class="btn ghost sm" data-world-zoom="0.15" type="button" aria-label="${esc(tr("worldZoomIn"))}">+</button>
              <button class="btn ghost sm" data-world-zoom="reset" type="button">${esc(tr("ixFit"))}</button>
            </div>
            <div class="world-legend">
              <div class="w-key"><span style="border-top:2px solid #B5BCCB"></span>${esc(tr("worldKeyRoom"))}</div>
              <div class="w-key"><span style="border-top:3px dashed #6B7487"></span>${esc(tr("worldKeyBridge"))}</div>
              <div class="w-key"><span style="border-top:2px dotted #3D63DD"></span>${esc(tr("worldKeyTrigger"))}</div>
              <div class="w-key"><span style="border-top:2px solid #0F766E"></span>${esc(tr("vaultLine"))}</div>
              <div class="muted">${esc(tr("worldDragHint"))}</div>
            </div>
          </div>
        </div>
        <aside class="world-inspector" aria-label="${esc(tr("ixSelection"))}">${inspectorHtml || renderOverviewInspector()}</aside>
      </div>
    `;
  }

  const WORLD_ZOOM = { min: 0.35, max: 1.6 };
  function applyWorldTransform() {
    const layer = document.getElementById("world-pan-layer");
    if (layer) layer.style.transform = `translate(${state.worldPanX}px,${state.worldPanY}px) scale(${state.worldZoom})`;
    const label = document.getElementById("world-zoom-label");
    if (label) label.textContent = `${Math.round(state.worldZoom * 100)}%`;
  }
  // The point under the cursor (or between two fingers) stays where it is.
  function zoomWorld(next, clientX, clientY) {
    const zoom = Math.min(WORLD_ZOOM.max, Math.max(WORLD_ZOOM.min, next));
    const layer = document.getElementById("world-pan-layer");
    if (layer && layer.getBoundingClientRect) {
      const box = layer.getBoundingClientRect();
      const grown = 1 - zoom / state.worldZoom;
      state.worldPanX += (clientX - box.left) * grown;
      state.worldPanY += (clientY - box.top) * grown;
    }
    state.worldZoom = zoom;
    applyWorldTransform();
  }

  function fitWorld() {
    const viewport = document.getElementById("world-viewport");
    const layer = document.getElementById("world-pan-layer");
    if (!viewport || !layer || !viewport.clientWidth) return false;
    const fit = Math.min(viewport.clientWidth / Number(layer.dataset.width), viewport.clientHeight / Number(layer.dataset.height), 1);
    state.worldZoom = Math.max(WORLD_ZOOM.min, Number(fit.toFixed(2)));
    state.worldPanX = 0;
    state.worldPanY = 0;
    return true;
  }

  // 4. TASKS
  function viewTasks() {
    const filters = [
      { id: "all", label: tr("all") },
      { id: "running", label: tr("running") },
      { id: "awaiting_approval", label: tr("awaiting") },
      { id: "completed", label: tr("done") }
    ];
    const list = state.taskFilter === "all" ? state.tasks : state.tasks.filter((t) => t.state === state.taskFilter);
    return `
      <div class="page"><div class="page-inner">
        <div class="page-head">
          <div><h1>${esc(tr("tasksTitle"))}</h1><p class="muted">${esc(tr("tasksSub"))}</p></div>
          <div class="page-actions">
            <button id="btn-new-task" class="btn primary sm" type="button">${svgIcon("plus", 16)} ${esc(tr("newTask"))}</button>
          </div>
        </div>
        <div style="display:flex;gap:8px;flex-wrap:wrap">
          ${filters.map((f) => `<button class="btn sm ${state.taskFilter === f.id ? "primary" : ""}" data-task-filter="${f.id}" type="button">${esc(f.label)}</button>`).join("")}
        </div>
        <div style="display:flex;flex-direction:column;gap:10px">
          ${list.length ? list.map((t) => {
            const ts = fmtTaskState(t.state);
            return `
            <div class="card rise" style="padding:15px 18px;display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
              <div style="min-width:0;flex:1 1 240px">
                <div style="font-weight:600">${esc(t.title)}</div>
                <div class="muted small">${esc(t.agent)} · <span class="mono">${esc(t.model)}</span> · ${esc(t.updated)}${t.error ? ` · <span style="color:var(--bad-ink)">${esc(errorText(t.error))}</span>` : ""}</div>
              </div>
              <div style="display:flex;align-items:center;gap:8px">
                <span class="chip ${ts.tone}">${esc(ts.label)}</span>
                ${t.state === "awaiting_approval" ? `
                  <button class="btn primary sm" data-approve-task="${esc(t.id)}" type="button">${esc(tr("approve"))}</button>
                  <button class="btn sm" data-reject-task="${esc(t.id)}" type="button">${esc(tr("reject"))}</button>
                ` : ""}
              </div>
            </div>
          `;
          }).join("") : `
            <div class="empty-state">
              <div class="empty-icon">${svgIcon("tasks", 28)}</div>
              <h3>${esc(tr("noTasks"))}</h3>
              <p class="muted small">${esc(tr("tkTraceEmpty"))}</p>
              <button id="btn-new-task" class="btn primary sm" type="button">${svgIcon("plus", 15)} ${esc(tr("newTask"))}</button>
            </div>
          `}
        </div>
      </div></div>
    `;
  }

  // Measured from finished local runs. Timestamps are whole seconds, so short runs read roughly.
  function localModelStats() {
    return state.profiles.filter((p) => p.kind === "openai_endpoint").map((profile) => {
      const runs = state.attempts
        .filter((a) => a.profile_id === profile.id && a.tokens && a.finished_at && a.started_at)
        .sort((a, b) => b.finished_at - a.finished_at);
      const seconds = (a) => Math.max(1, a.finished_at - a.started_at);
      const sum = (pick) => runs.reduce((total, a) => total + pick(a), 0);
      const output = sum((a) => Number(a.tokens.output || 0));
      const last = runs[0];
      return {
        profile, runs: runs.length, output,
        input: sum((a) => Number(a.tokens.input || 0)),
        lastTps: last ? Number(last.tokens.output || 0) / seconds(last) : null,
        avgTps: runs.length ? output / sum(seconds) : null,
        lastSeconds: last ? seconds(last) : null
      };
    });
  }

  function renderLocalModelSpeed() {
    const stats = localModelStats();
    if (!stats.length) return "";
    const speed = (v) => (v === null ? "—" : `${v >= 10 ? Math.round(v) : v.toFixed(1)} tok/s`);
    const cell = (label, value) => `<div style="min-width:0"><span class="muted small" style="display:block">${esc(label)}</span><b class="num">${esc(value)}</b></div>`;
    return `
      <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
        <h2>${esc(tr("localSpeed"))}</h2>
        ${stats.map((s) => `
          <div style="display:flex;flex-direction:column;gap:6px;border-top:1px solid var(--border-soft);padding-top:10px">
            <b style="overflow-wrap:anywhere">${esc(s.profile.name)}</b>
            ${s.runs ? `<div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(110px,1fr));gap:10px">
              ${cell(tr("speedLast"), speed(s.lastTps))}${cell(tr("speedAvg"), speed(s.avgTps))}${cell(tr("lastDuration"), `${s.lastSeconds} s`)}
              ${cell(tr("tokensInOut"), `${fmtNum(s.input)} / ${fmtNum(s.output)}`)}${cell(tr("runsCount"), String(s.runs))}
            </div>` : `<span class="muted small">${esc(tr("noRuns"))}</span>`}
          </div>`).join("")}
        <p class="muted small" style="margin:0">${esc(tr("speedNote"))}</p>
      </section>`;
  }

  // 5. PROFILES & LOCAL MODELS
  function viewProfiles() {
    const rt = state.ollamaRuntime || { state: "stopped", progress_percent: 0, message: "", logs: "", gpu_detected: false, gpu_vendor: "none", gpu_summary: "", metrics: null };
    const m = rt.metrics || {};
    const ramUsedGb = m.ram_used_gb !== undefined && m.ram_used_gb !== null && m.ram_total_gb ? Number(m.ram_used_gb).toFixed(1) : null;
    const ramTotalGb = m.ram_total_gb ? Number(m.ram_total_gb).toFixed(1) : null;
    const ramPct = Number(m.ram_percent || 0);
    const ramTone = ramPct >= 90 ? "bad" : ramPct >= 75 ? "warn" : "ok";
    const cpuFreqLabel = m.cpu_freq_ghz ? `${Number(m.cpu_freq_ghz).toFixed(2)} GHz` : "—";
    const cpuLoadLabel = m.cpu_load_1m !== undefined && m.cpu_load_1m !== null ? Number(m.cpu_load_1m).toFixed(2) : "—";
    const cpuPct = typeof m.cpu_percent === "number" ? Math.min(100, m.cpu_percent) : null;
    const tempVal = m.temp_c !== undefined && m.temp_c !== null ? Number(m.temp_c) : null;
    const tempLabel = tempVal !== null ? `${tempVal.toFixed(1)} °C` : tr("pfNoSensor");
    const tempTone = tempVal !== null ? (tempVal >= 85 ? "bad" : tempVal >= 72 ? "warn" : "ok") : "mute";
    const vramUsedGb = m.vram_used_gb !== undefined && m.vram_used_gb !== null ? Number(m.vram_used_gb).toFixed(1) : null;
    const vramTotalGb = m.vram_total_gb ? Number(m.vram_total_gb).toFixed(1) : null;
    const gpuActive = Boolean(m.ollama_gpu_active);
    const gpuModeLabel = serverText(m.ollama_gpu_mode) || (state.localModelsStatus && state.localModelsStatus.reachable ? (gpuActive ? tr("pfGpuOn") : tr("pfCpuMode")) : tr("pfServerStopped"));
    const limitsText = serverText(m.limits_status) || tr("pfNoLimits");
    const hasLimitWarn = Boolean(m.limits_status) && !m.limits_status.toLowerCase().includes("brez");

    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div><h1>${esc(tr("profilesTitle"))}</h1><p class="muted">${esc(tr("profilesSub"))}</p></div>
          <button class="btn primary" data-open-profile-modal="" type="button">${svgIcon("plus", 18)} ${esc(tr("newProfile"))}</button>
        </div>

        <section class="hw-telemetry-banner">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap">
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <span class="chip ${gpuActive ? "t-ok" : (state.localModelsStatus && state.localModelsStatus.reachable ? "t-warn" : "t-mute")}">
                ${gpuActive ? tr("pfSessGpu") : (state.localModelsStatus && state.localModelsStatus.reachable ? tr("pfSessCpu") : tr("pfSessStopped"))} · ${esc(gpuModeLabel)}
              </span>
              <span class="chip ${rt.gpu_detected ? "t-info" : "t-mute"}" title="${esc(tr("pfGpuDetected"))}">
                ${esc(serverText(rt.gpu_summary) || tr("lxCheckGpu"))}
              </span>
            </div>
            ${state.token && state.localModelsStatus && state.localModelsStatus.enabled ? `
              <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
                <button id="btn-lm-auto-gpu" class="btn primary sm" ${state.localModelBusy === "runtime" ? "disabled" : ""} type="button">
                  ${state.localModelBusy === "runtime" ? tr("lxSetupGpu") : tr("lxAutoGpu")}
                </button>
                ${state.localModelsStatus.reachable ? `<button id="btn-lm-runtime-stop" class="btn sm" ${state.localModelBusy === "runtime" ? "disabled" : ""} type="button">${esc(tr("rmStopZero"))}</button>` : ""}
              </div>
            ` : ""}
          </div>

          <div class="hw-grid">
            <div class="hw-tile">
              <span class="hw-tile-label">RAM</span>
              <span class="hw-tile-val">${ramTotalGb ? `${ramUsedGb || "—"} / ${ramTotalGb} GB` : "—"}</span>
              <span class="hw-tile-sub">${ramTotalGb ? tr("pfRamUse", { pct: ramPct }) : tr("pfNoData")}</span>
              ${ramTotalGb ? `<div class="hw-bar"><div class="hw-bar-fill ${ramTone}" style="width:${Math.min(100, ramPct)}%"></div></div>` : ""}
            </div>
            <div class="hw-tile">
              <span class="hw-tile-label">CPU</span>
              <span class="hw-tile-val">${cpuPct === null ? esc(cpuFreqLabel) : `${cpuPct} %`}</span>
              <span class="hw-tile-sub">${m.cpu_cores || "?"} ${esc(tr("ovCores"))} · ${esc(cpuFreqLabel)} · load ${esc(cpuLoadLabel)}</span>
              ${cpuPct === null ? "" : `<div class="hw-bar"><div class="hw-bar-fill ${cpuPct >= 90 ? "bad" : cpuPct >= 75 ? "warn" : "ok"}" style="width:${cpuPct}%"></div></div>`}
            </div>
            <div class="hw-tile">
              <span class="hw-tile-label">${esc(tr("pfTemp"))}</span>
              <span class="hw-tile-val" style="color:${tempTone === "bad" ? "var(--bad)" : tempTone === "warn" ? "var(--warn)" : "var(--ink)"}">${esc(tempLabel)}</span>
              <span class="hw-tile-sub">${tempVal !== null ? (tempVal >= 85 ? tr("pfTempHigh") : tr("pfTempNormal")) : tr("pfSensorHidden")}</span>
            </div>
            <div class="hw-tile">
              <span class="hw-tile-label">GPU / VRAM</span>
              <span class="hw-tile-val">${vramTotalGb ? `${vramUsedGb || "—"} / ${vramTotalGb} GB` : (vramUsedGb ? tr("pfGbInVram", { gb: vramUsedGb }) : (rt.gpu_detected ? (rt.gpu_vendor || "GPU").toUpperCase() : tr("pfNoGpu")))}</span>
              <span class="hw-tile-sub">${vramUsedGb ? tr("lxActiveVram", { gb: vramUsedGb }) : (gpuActive ? tr("lxPassthrough") : tr("lxZeroVram"))}</span>
            </div>
            <div class="hw-tile">
              <span class="hw-tile-label">${esc(tr("pfLimits"))}</span>
              <span class="hw-tile-val" style="font-size:13px;color:${hasLimitWarn ? "var(--warn-ink)" : "var(--ok)"}">${hasLimitWarn ? tr("pfWarning") : tr("pfNoLimitsMark")}</span>
              <span class="hw-tile-sub" title="${esc(limitsText)}">${esc(limitsText)}</span>
            </div>
          </div>

          ${state.token && state.localModelsStatus && state.localModelsStatus.enabled ? `
            <div style="display:flex;gap:10px;align-items:center;flex-wrap:wrap;padding-top:8px;border-top:1px solid var(--border-soft)">
              <label style="display:flex;align-items:center;gap:6px;font-size:12.5px;cursor:pointer">
                <input id="chk-ollama-gpu" type="checkbox" ${state.useGpu ? "checked" : ""}>
                ${esc(tr("lxUseGpu"))}
              </label>
              <select id="sel-ollama-gpu-vendor" class="input" style="width:auto;min-height:30px;padding:3px 8px;font-size:12px">
                <option value="nvidia" ${state.gpuVendor === "nvidia" ? "selected" : ""}>NVIDIA GPU (CUDA)</option>
                <option value="amd" ${state.gpuVendor === "amd" ? "selected" : ""}>AMD GPU</option>
              </select>
              <button id="btn-lm-runtime-start" class="btn sm" ${state.localModelBusy === "runtime" ? "disabled" : ""} type="button">${state.localModelBusy === "runtime" ? tr("pfStarting") : (state.localModelsStatus.reachable ? tr("pfApplyRestart") : tr("pfStartOllama"))}</button>
            </div>
          ` : ""}
        </section>

        ${renderLocalModelSpeed()}

        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px;background:#F9FAFF;border-color:#D6DFFB">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap">
            <div class="eyebrow">${esc(tr("quickPresets"))}</div>
            ${state.localModelsStatus ? `
              <span class="chip ${state.localModelsStatus.reachable ? "t-ok" : (state.localModelsStatus.enabled ? "t-warn" : "t-mute")}">
                ${state.localModelsStatus.reachable
                  ? esc(tr("pfServerActive", { idle: state.localModelsStatus.auto_unload_idle }))
                  : state.localModelsStatus.enabled
                    ? tr("pfLocalStopped")
                    : tr("pfRuntimeOff")}
              </span>
            ` : ""}
          </div>
          ${state.token && state.localModelsStatus && state.localModelsStatus.enabled ? `
            <p class="muted small" style="margin:0">${tr("pfModelsNote")}</p>
            ${(() => {
              const pct = state.localModelsStatus.reachable ? 100 : (rt.progress_percent || 0);
              const tone = rt.state === "error" ? "var(--bad)" : (state.localModelsStatus.reachable || rt.state === "running") ? "var(--ok)" : "var(--brand)";
              const label = state.localModelsStatus.reachable ? tr("pfReady") : (serverText(rt.message) || (rt.state === "starting" ? tr("pfIgniting") : tr("pfStopped")));
              return `
                <div style="display:flex;flex-direction:column;gap:6px;padding:10px 12px;background:#fff;border:1px solid var(--border-soft);border-radius:10px">
                  <div style="display:flex;justify-content:space-between;align-items:center;font-size:12px">
                    <span><b>${esc(tr("pfOllamaStateLbl"))}</b> ${esc(label)}</span>
                    <span class="mono">${pct}%</span>
                  </div>
                  <div style="height:8px;background:#E8ECF8;border-radius:999px;overflow:hidden">
                    <div style="height:100%;width:${pct}%;background:${tone};transition:width 0.4s ease"></div>
                  </div>
                  ${rt.logs ? `
                    <details ${rt.state === "error" || rt.state === "starting" ? "open" : ""}>
                      <summary class="muted small" style="cursor:pointer">${esc(tr("pfOllamaLogs"))}</summary>
                      <pre style="margin:6px 0 0;padding:8px;background:#0F172A;color:#E2E8F0;border-radius:8px;font-size:11px;max-height:180px;overflow:auto;white-space:pre-wrap">${esc(rt.logs)}</pre>
                    </details>
                  ` : ""}
                </div>
              `;
            })()}
          ` : ""}
          <div class="model-grid">
            ${state.presets.map((pr) => {
              const lm = state.localModelsStatus && Array.isArray(state.localModelsStatus.models)
                ? state.localModelsStatus.models.find((x) => x.id === pr.id)
                : null;
              const busy = state.localModelBusy === pr.id || Boolean(lm && lm.pulling);
              const badge = lm
                ? (lm.pulling ? `<span class="chip t-warn">${esc(tr("pfPulling", { pct: lm.pull_percent || 0 }))}</span>` : lm.running ? `<span class="chip t-ok">${esc(tr("pfLoaded"))}</span>` : lm.installed ? `<span class="chip t-info">${esc(tr("pfInstalledSleep"))}</span>` : `<span class="chip t-mute">${esc(tr("pfNotInstalled2"))}</span>`)
                : `<span class="chip t-info">${esc(pr.quantization)}</span>`;
              const ollamaUp = Boolean((state.localModelsStatus && state.localModelsStatus.reachable) || (state.ollamaRuntime && state.ollamaRuntime.state === "running"));
              const canManage = Boolean(state.token && state.localModelsStatus && state.localModelsStatus.enabled && ollamaUp);
              return `
                <div class="card" style="padding:16px;display:flex;flex-direction:column;gap:8px">
                  <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:8px">
                    <h3 style="word-break:break-word">${esc(pr.display_name)}</h3>
                    ${badge}
                  </div>
                  <div class="mono muted">${esc(pr.ollama_tag || pr.model)}</div>
                  <div class="small muted">${esc(pr.default_origin)} · ${fmtNum(pr.context_window)} ctx${pr.vram_gb_estimate ? ` · ~${pr.vram_gb_estimate} GB VRAM` : ""}</div>
                  ${lm && lm.pulling ? `
                    <div style="display:flex;flex-direction:column;gap:4px">
                      <div style="display:flex;justify-content:space-between;font-size:11px" class="muted">
                        <span>${esc(lm.pull_status || tr("pfDownloading"))}</span>
                        <span class="mono">${lm.pull_total_mb ? `${lm.pull_completed_mb} / ${lm.pull_total_mb} MB (${lm.pull_percent}%)` : `${lm.pull_percent}%`}</span>
                      </div>
                      <div style="height:6px;background:#E8ECF8;border-radius:999px;overflow:hidden">
                        <div style="height:100%;width:${lm.pull_percent || 1}%;background:var(--brand);transition:width 0.4s ease"></div>
                      </div>
                    </div>
                  ` : ""}
                  ${lm && lm.pull_error ? `<div class="chip t-bad" style="white-space:normal;font-size:11px">${esc(tr("pfPullError", { err: lm.pull_error }))}</div>` : ""}
                  <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:4px">
                    ${canManage && (!lm || !lm.installed) ? `<button class="btn sm" data-lm-action="install" data-lm-id="${esc(pr.id)}" ${busy ? "disabled" : ""} type="button">${busy ? tr("pfPulling2", { pct: lm && lm.pull_percent ? `${lm.pull_percent}%` : "..." }) : tr("wiInstall")}</button>` : ""}
                    ${!canManage && state.localModelsStatus && state.localModelsStatus.enabled ? `<span class="muted small">${tr("pfStartFirst")}</span>` : ""}
                    ${canManage && lm && lm.installed && !lm.running ? `<button class="btn primary sm" data-lm-action="start" data-lm-id="${esc(pr.id)}" ${busy ? "disabled" : ""} type="button">${busy ? tr("pfStarting") : tr("wiStart")}</button>` : ""}
                    ${canManage && lm && lm.running ? `<button class="btn sm" data-lm-action="stop" data-lm-id="${esc(pr.id)}" ${busy ? "disabled" : ""} type="button">${esc(tr("pfStopVram"))}</button>` : ""}
                    <button class="btn primary sm" data-open-profile-modal="${esc(pr.id)}" type="button">${svgIcon("bolt", 15)} ${esc(tr("usePreset"))}</button>
                  </div>
                </div>
              `;
            }).join("")}
          </div>
          ${state.token && state.localModelsStatus && state.localModelsStatus.enabled && ((state.localModelsStatus && state.localModelsStatus.reachable) || (state.ollamaRuntime && state.ollamaRuntime.state === "running")) ? `
            <form id="ollama-custom-pull-form" style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;padding-top:8px;border-top:1px solid var(--border-soft)">
              <input id="ollama-custom-tag" class="input mono" style="flex:1;min-width:220px" required placeholder="${esc(tr("lyPullHint"))}">
              <button class="btn sm" type="submit">${esc(tr("pfPullModel"))}</button>
            </form>
            ${(state.ollamaRuntime && Array.isArray(state.ollamaRuntime.pulls) && state.ollamaRuntime.pulls.filter((p) => !state.presets.some((pr) => pr.id === p.model_tag || pr.ollama_tag === p.model_tag)).length) ? `
              <div style="display:flex;flex-direction:column;gap:6px">
                ${state.ollamaRuntime.pulls.filter((p) => !state.presets.some((pr) => pr.id === p.model_tag || pr.ollama_tag === p.model_tag)).map((p) => `
                  <div class="card" style="padding:10px;background:#fff;display:flex;flex-direction:column;gap:4px">
                    <div style="display:flex;justify-content:space-between;font-size:12px">
                      <b class="mono">${esc(p.model_tag)}</b>
                      <span>${p.error ? esc(tr("rmError", { err: serverText(p.error) })) : `${esc(serverText(p.status))} · ${p.percent}%${p.total_mb ? ` (${p.completed_mb}/${p.total_mb} MB)` : ""}`}</span>
                    </div>
                    <div style="height:6px;background:#E8ECF8;border-radius:999px;overflow:hidden">
                      <div style="height:100%;width:${p.percent || 0}%;background:${p.error ? "var(--bad)" : "var(--brand)"}"></div>
                    </div>
                  </div>
                `).join("")}
              </div>
            ` : ""}
          ` : ""}
        </section>

        <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;margin-top:4px">
          <h2>${esc(tr("ixLinkedProfiles"))} (${state.profiles.length})</h2>
          <button class="btn sm" data-open-profile-modal="" type="button">${svgIcon("plus", 14)} ${esc(tr("pfAddProfile"))}</button>
        </div>

        ${state.profiles.length ? `
          <div class="model-grid">
            ${state.profiles.map((p) => {
              const dk = fmtDriverKind(p.kind);
              const st = fmtProfileStatus(p.status);
              const linkedAgents = state.agents.filter((a) => a.profileId === p.id);
              const isCli = p.kind === "claude_cli" || p.kind === "codex_cli" || p.kind === "antigravity_cli";
              return `
              <section class="card section-card rise">
                <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:10px">
                  <div style="min-width:0">
                    <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap;margin-bottom:4px">
                      <span class="chip ${dk.cls}" style="font-size:11px;padding:2px 8px">${esc(dk.label)}</span>
                    </div>
                    <h3 style="font-size:16px">${esc(p.name)}</h3>
                  </div>
                  <span class="chip ${st.tone}">${esc(st.label)}</span>
                </div>
                ${p.kind === "openai_endpoint" ? `
                  <div class="kv"><span class="muted">${esc(tr("pfDefaultModel"))}</span><span class="mono" style="text-align:right;word-break:break-all">${esc(p.model)}</span></div>
                  <div class="kv"><span class="muted">${esc(tr("pfAddress"))}</span><span class="mono">${esc(p.origin)}</span></div>
                ` : `
                  <div class="kv"><span class="muted">${esc(tr("pfExecution"))}</span><span class="small">${st.ready ? tr("pfSandboxIn") : tr("pfNeedLogin")}</span></div>
                `}
                ${p.tps ? `<div class="kv"><span class="muted">${esc(tr("speedLbl"))}</span><span class="num" style="font-weight:700;color:var(--ok-ink)">${p.tps} tok/s · ${fmtNum(p.tpm)} TPM</span></div>` : ""}
                <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
                  <span class="muted small">${esc(tr("pfAgentsColon"))}</span>
                  ${linkedAgents.length
                    ? linkedAgents.map((a) => `<button class="agent-link-pill" data-inspect-agent="${esc(a.id)}" type="button">${esc(a.name)}</button>`).join("")
                    : `<span class="muted small">${esc(tr("pfNoAgentsLinked"))}</span>`}
                </div>
                ${state.token ? `
                  <div style="display:flex;gap:8px;flex-wrap:wrap;margin-top:auto;padding-top:4px">
                    ${p.kind === "claude_cli" && (!p.subscriptionOptIn || p.status === "subscription_required") ? `<button class="btn primary sm" data-enable-claude-consent="${esc(p.id)}" type="button">${esc(tr("pfEnableClaude"))}</button>` : ""}
                    ${isCli && !st.ready && p.status !== "subscription_required" ? `<button class="btn primary sm" data-cli-login="${esc(p.id)}" type="button">${svgIcon("key", 14)} ${esc(tr("pfSignInConnect"))}</button>` : ""}
                    ${st.ready ? `<button class="btn primary sm" data-new-agent-for-profile="${esc(p.id)}" type="button">${svgIcon("plus", 14)} ${esc(tr("chatNewAgent"))}</button>` : ""}
                    ${isCli && st.ready ? `<button class="btn sm" data-cli-login="${esc(p.id)}" type="button">${esc(tr("pfReconnect"))}</button>` : ""}
                    ${p.kind === "openai_endpoint" ? `<button class="btn sm" data-edit-endpoint="${esc(p.id)}" type="button">${esc(tr("pfEditEndpoint"))}</button>` : ""}
                    <button class="btn ghost sm" data-check-runtime="${esc(p.id)}" type="button" title="${esc(tr("pfCheckTitle"))}">${svgIcon("refresh", 14)} ${esc(tr("pfCheck"))}</button>
                  </div>
                ` : ""}
              </section>
            `;
            }).join("")}
          </div>
        ` : `
          <div class="empty-state">
            <div class="empty-icon">${svgIcon("cpu", 28)}</div>
            <h3>${esc(tr("pfNoProfileTitle"))}</h3>
            <p class="muted small" style="max-width:440px">${esc(tr("pfNoProfileText"))}</p>
            <button class="btn primary sm" data-open-profile-modal="" type="button">${svgIcon("plus", 15)} ${esc(tr("pfAddFirst"))}</button>
          </div>
        `}
      </div></div>
    `;
  }

  // 6. USAGE & TPM + 5H & WEEKLY LIMITS (100% real backend observations & org budget)
  function viewUsage() {
    const m = computeMetrics();
    const pct7d = m.orgWeeklyLimit ? Math.min(100, Math.round((m.tokens7d / m.orgWeeklyLimit) * 100)) : null;
    const signals = (state.inefficiency && Array.isArray(state.inefficiency.signals)) ? state.inefficiency.signals : [];
    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div><h1>${esc(tr("usageTitle"))}</h1><p class="muted">${esc(tr("usageSub"))}</p></div>
          <button id="btn-refresh-usage" class="btn sm" type="button">${svgIcon("refresh", 16)} ${esc(tr("usRefresh"))}</button>
        </div>

        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
          <div>
            <h2>${esc(tr("usSubLimits"))}</h2>
            <p class="muted small">${esc(tr("usSubNote"))}</p>
          </div>
          <div class="model-grid">${renderLimitCards()}</div>
        </section>

        ${accessOverviewHtml()}

        <details class="card" style="padding:14px 18px">
          <summary>${esc(tr("usOwnBudget"))}</summary>
          <div style="display:flex;flex-direction:column;gap:8px;margin-top:10px">
            <span class="muted small">${tr("usRecorded", { n: fmtNum(m.tokens7d), of: m.orgWeeklyLimit ? tr("usOfLimit", { limit: fmtNum(m.orgWeeklyLimit), pct: pct7d }) : "" })}</span>
            <form id="limits-form" style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
              <label class="small muted" for="inp-lim-7d">${esc(tr("us7dBudget"))}</label>
              <input id="inp-lim-7d" type="number" min="0" step="100000" class="input num" style="width:160px;min-height:36px;padding:4px 8px" value="${esc(m.orgWeeklyLimit ?? "")}" placeholder="neomejeno">
              <button class="btn sm primary" type="submit">${esc(tr("usSaveServer"))}</button>
            </form>
          </div>
        </details>

        <div class="kpi-grid">
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("kpiTpm"))}</span><span class="kpi-value" style="color:var(--primary)">${fmtNum(m.tpm)}</span><span class="kpi-sub">tokens / min</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("kpiTps"))}</span><span class="kpi-value" style="color:var(--ok-ink)">${m.avgTps} tok/s</span><span class="kpi-sub">${esc(tr("outputLbl"))}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("inputLbl"))} / ${esc(tr("outputLbl"))}</span><span class="kpi-value">${fmtNum(m.totalInput)}</span><span class="kpi-sub">${esc(tr("outputLbl"))}: ${fmtNum(m.totalOutput)}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("cachedLbl"))}</span><span class="kpi-value">${m.cachePct}%</span><span class="kpi-sub">${esc(tr("lmCachedTokens", { n: fmtNum(m.totalCached) }))}</span></div>
        </div>

        <div class="card" style="padding:12px 16px;background:#F6F8FF;border-color:#D6DFFB;font-size:13px">${esc(tr("usageNotice"))}</div>

        <section class="card chart-wrap">
          <div class="chart-head"><h2>${esc(tr("tpmHistory"))}</h2><span class="chip t-info num">${fmtNum(m.tpm)} TPM</span></div>
          ${renderSparklineSvg(state.tpmSeries)}
        </section>

        ${signals.length ? `
          <section class="card section-card">
            <h2>${esc(tr("usInefficiency"))}</h2>
            ${signals.slice(0, 6).map((s) => `<div class="kv"><span>${esc(s.kind || s.signal || "signal")}</span><span class="chip t-warn">${esc(s.count || "")}</span></div>`).join("")}
          </section>
        ` : ""}

        <div class="card usage-table-wrap" style="overflow:auto">
          <table class="usage-table">
            <thead>
              <tr><th>${esc(tr("stateLbl"))}</th><th>${esc(tr("driverLbl"))}</th><th>${esc(tr("inputLbl"))} · ${esc(tr("cachedLbl"))} · ${esc(tr("outputLbl"))}</th><th>${esc(tr("speedLbl"))}</th><th>${esc(tr("costLbl"))}</th></tr>
            </thead>
            <tbody>
              ${state.attempts.length ? state.attempts.map((a) => {
                const dur = a.finished_at && a.started_at ? Math.max(1, a.finished_at - a.started_at) : 0;
                const tps = dur && a.tokens ? Math.round((a.tokens.output || 0) / dur) : 0;
                const tokStr = a.tokens ? `${fmtNum(a.tokens.input)} · ${fmtNum(a.tokens.cached_input)} · ${fmtNum(a.tokens.output)}` : tr("unknown");
                return `<tr><td><span class="chip ${a.state === "completed" ? "t-ok" : "t-warn"}">${esc(a.state)}</span></td><td><b>${esc(a.model || a.driver_kind)}</b><div class="muted small">${esc(a.driver_kind)}</div></td><td class="num">${esc(tokStr)}</td><td class="num">${tps ? `${tps} tok/s` : esc(tr("unknown"))}</td><td class="muted">${a.cost_eur ? `${esc(a.cost_eur)} €` : esc(tr("unknown"))}</td></tr>`;
              }).join("") : `<tr><td colspan="5" class="muted">${esc(tr("usNoAttempts"))}</td></tr>`}
            </tbody>
          </table>
        </div>

        <div class="usage-cards">
          ${state.attempts.map((a) => {
            const dur = a.finished_at && a.started_at ? Math.max(1, a.finished_at - a.started_at) : 0;
            const tps = dur && a.tokens ? Math.round((a.tokens.output || 0) / dur) : 0;
            return `<div class="card" style="padding:14px;display:flex;flex-direction:column;gap:6px"><div style="display:flex;justify-content:space-between;align-items:center;gap:8px"><b>${esc(a.model || a.driver_kind)}</b><span class="chip ${a.state === "completed" ? "t-ok" : "t-warn"}">${esc(a.state)}</span></div><div class="kv"><span class="muted">${esc(tr("speedLbl"))}</span><span class="num" style="font-weight:700;color:var(--ok-ink)">${tps ? `${tps} tok/s` : esc(tr("unknown"))}</span></div><div class="kv"><span class="muted">${esc(tr("inputLbl"))} / ${esc(tr("outputLbl"))}</span><span class="num">${a.tokens ? `${fmtNum(a.tokens.input)} / ${fmtNum(a.tokens.output)}` : esc(tr("unknown"))}</span></div></div>`;
          }).join("")}
        </div>
      </div></div>
    `;
  }

  // 7. ROOMS & ORGANIZATION
  function canWriteRoom() {
    return Boolean(state.token && state.actor && ["owner", "admin", "member"].includes(state.actor.role)
      && ["write", "admin"].includes(state.actor.scope));
  }

  function questionIsOpen(question) {
    return question.status === "open" && question.expires_at * 1000 > Date.now();
  }

  // The one way to change the open room: the previous room's messages and questions must not stay under it.
  function setActiveRoom(id) {
    if (id === state.activeRoomId) return false;
    state.activeRoomId = id;
    state.roomMessages = [];
    state.roomQuestions = [];
    state.questionsLoadedRoom = null;
    return true;
  }

  async function loadRoomMessages() {
    const token = state.token, org = state.orgId, room = state.activeRoomId;
    if (!token || !org || !room) return;
    const page = await safeGet(`/v1/orgs/${org}/collaboration/rooms/${room}/messages`, { messages: [] });
    if (token !== state.token || org !== state.orgId || room !== state.activeRoomId) return;
    state.roomMessages = visibleMessages(page);
    await loadRoomQuestions();
  }

  async function loadRoomQuestions(shouldRender = true, before = state.roomQuestionsBefore) {
    const token = state.token, org = state.orgId, room = state.activeRoomId;
    if (!token || !org || !room) return;
    if (state.questionsLoadedRoom !== room) before = null;
    const generation = ++questionGeneration;
    const current = () => token === state.token && org === state.orgId && room === state.activeRoomId && generation === questionGeneration;
    try {
      const suffix = before === null ? "" : `&before=${encodeURIComponent(before)}`;
      const result = await apiFetch(`/v1/orgs/${org}/collaboration/rooms/${room}/questions?limit=50${suffix}`);
      if (!current()) return;
      state.roomQuestions = result.data && Array.isArray(result.data.questions) ? result.data.questions.slice(0, 50) : [];
      state.questionsNextBefore = result.data ? result.data.next_before : null;
      state.questionLoadError = false;
      if (state.questionExpiryTimer) clearTimeout(state.questionExpiryTimer);
      const expiries = state.roomQuestions.filter(questionIsOpen).map((q) => q.expires_at * 1000);
      state.questionExpiryTimer = expiries.length ? setTimeout(() => {
        state.questionExpiryTimer = null;
        if (current()) loadRoomQuestions();
      }, Math.min(Math.max(1, Math.min(...expiries) - Date.now() + 1), 2147483647)) : null;
    } catch (_) {
      if (!current()) return;
      state.roomQuestions = [];
      state.questionsNextBefore = null;
      state.questionLoadError = true;
    }
    state.questionsLoadedRoom = room;
    state.roomQuestionsBefore = before;
    if (shouldRender) render();
  }

  function renderRoomQuestions() {
    if (state.questionsLoadedRoom !== state.activeRoomId) return "";
    return `<section aria-label="${esc(tr("roomQuestionsTitle"))}" style="display:flex;flex-direction:column;gap:10px">
      <h3>${esc(tr("roomQuestionsTitle"))}</h3>
      ${state.questionLoadError ? `<p role="status">${esc(tr("questionLoadFailed"))} <button class="btn sm" data-question-page="latest" type="button">${esc(tr("questionRetry"))}</button></p>` : ""}
      ${state.roomQuestions.map((q) => {
        const open = questionIsOpen(q);
        const status = q.status === "open" && !open ? "expired" : q.status;
        const pending = state.questionSubmissions[q.id];
        const answers = q.kind === "boolean" ? [
          { label: tr("questionYes"), answer: { kind: "boolean", value: true } },
          { label: tr("questionNo"), answer: { kind: "boolean", value: false } }
        ] : (q.choices || []).slice(0, 8).map((label, index) => ({ label, answer: { kind: "choice", index } }));
        return `<div class="card" style="padding:12px;display:flex;flex-direction:column;gap:8px">
          <p style="margin:0;white-space:pre-wrap">${esc(q.prompt)}</p>
          <span class="small muted">${esc(tr(status === "answered" ? "questionAnswered" : status === "expired" ? "questionExpired" : "questionOpen"))}</span>
          <div style="display:flex;gap:8px;flex-wrap:wrap">${answers.map(({ label, answer }, index) => {
            const chosen = q.answer && JSON.stringify(q.answer) === JSON.stringify(answer);
            const disabled = !open || !canWriteRoom() || (pending && (pending.pending || JSON.stringify(pending.answer) !== JSON.stringify(answer)));
            return `<button class="btn sm ${chosen ? "primary" : ""}" data-question-answer="${esc(q.id)}" data-answer-index="${index}" type="button" ${disabled ? "disabled" : ""}>${esc(label)}${chosen ? " ✓" : ""}</button>`;
          }).join("")}</div>
          ${open && !canWriteRoom() ? `<span class="small muted">${esc(tr("questionReadOnly"))}</span>` : ""}
        </div>`;
      }).join("")}
      <div style="display:flex;gap:8px">
        ${state.questionsNextBefore != null ? `<button class="btn sm" data-question-page="older" type="button">${esc(tr("questionOlder"))}</button>` : ""}
        ${state.roomQuestionsBefore != null ? `<button class="btn sm" data-question-page="latest" type="button">${esc(tr("questionLatest"))}</button>` : ""}
      </div>
    </section>`;
  }

  async function answerRoomQuestion(id, index) {
    const question = state.roomQuestions.find((q) => q.id === id && q.room_id === state.activeRoomId);
    if (!question || !questionIsOpen(question) || !canWriteRoom() || !Number.isInteger(index)) return;
    let answer;
    if (question.kind === "boolean" && (index === 0 || index === 1)) answer = { kind: "boolean", value: index === 0 };
    else if (question.kind === "choice" && index >= 0 && index < question.choices.length && index < 8) answer = { kind: "choice", index };
    else return;
    const prior = state.questionSubmissions[id];
    if (prior && (prior.pending || JSON.stringify(prior.answer) !== JSON.stringify(answer))) return;
    const submission = prior || { key: `ui-q-${Date.now()}-${Math.random().toString(36).slice(2)}`, answer };
    submission.pending = true;
    state.questionSubmissions[id] = submission;
    const token = state.token, org = state.orgId, room = state.activeRoomId;
    render();
    try {
      const result = await apiFetch(`/v1/orgs/${org}/collaboration/questions/${id}/answer`, {
        method: "POST", headers: { "Idempotency-Key": submission.key }, body: { answer: submission.answer }
      });
      if (token !== state.token || org !== state.orgId) return;
      if (room === state.activeRoomId) state.roomQuestions = state.roomQuestions.map((q) => q.id === id ? result.data : q);
      showToast(tr("questionAnswerSaved"), "ok");
    } catch (err) {
      if (token !== state.token || org !== state.orgId) return;
      showToast(errText(err), "bad");
      if (err.status && room === state.activeRoomId) await loadRoomQuestions(false);
    } finally {
      if (token === state.token && org === state.orgId) {
        submission.pending = false;
        render();
      }
    }
  }

  function viewRooms() {
    return `
      <div class="page"><div class="page-inner">
        <div class="page-head">
          <div><h1>${esc(tr("roomsTitle"))}</h1><p class="muted">${esc(tr("roomsSub"))}</p></div>
        </div>
        <div class="two-col">
          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center"><h2>${esc(tr("roomsCharter"))}</h2><span class="chip t-mute">Rev. ${esc(state.charter.revision || 0)}</span></div>
            <form id="charter-form" style="display:flex;flex-direction:column;gap:10px">
              <div><label class="eyebrow" for="ch-purpose">${esc(tr("roomsPurpose"))}</label><textarea id="ch-purpose" class="input" rows="2" placeholder="${esc(tr("roomsPurposeHint"))}">${esc(state.charter.purpose || "")}</textarea></div>
              <div><label class="eyebrow" for="ch-instr">${esc(tr("roomsInstr"))}</label><textarea id="ch-instr" class="input" rows="3" placeholder="${esc(tr("roomsInstrHint"))}">${esc(state.charter.instructions || "")}</textarea></div>
              <div><button class="btn primary sm" type="submit">${esc(tr("roomsSaveCharter"))}</button></div>
            </form>
          </section>

          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center">
              <h2>${esc(tr("roomsCollab"))}</h2>
              <button id="btn-new-room" class="btn sm" type="button">${svgIcon("plus", 15)} ${esc(tr("roomsNew"))}</button>
            </div>
            ${state.rooms.length ? `
              <div style="display:flex;gap:6px;flex-wrap:wrap">
                ${state.rooms.map((r) => `<button class="btn sm ${r.id === state.activeRoomId ? "primary" : ""}" data-select-room="${esc(r.id)}" type="button">${esc(r.name)}</button>`).join("")}
              </div>
              <div style="max-height:220px;overflow-y:auto;display:flex;flex-direction:column;gap:8px;padding:8px 0">
                ${state.roomMessages.length ? state.roomMessages.map((rm) => `<div style="padding:8px 10px;background:var(--surface-soft);border-radius:10px"><div class="small muted">${esc(authorName(rm))}</div><div>${esc(rm.content || "")}</div></div>`).join("") : `<p class="muted small">${esc(tr("roomsNoMessages"))}</p>`}
              </div>
              ${renderRoomQuestions()}
              <form id="room-msg-form" data-room-id="${esc(state.activeRoomId || "")}" style="display:flex;gap:8px">
                <input id="room-msg-input" class="input" placeholder="${esc(tr("roomsMsgPlaceholder"))}">
                <button class="btn primary sm" type="submit">${esc(tr("send"))}</button>
              </form>
            ` : `<p class="muted small">${esc(tr("roomsNone"))}</p>`}
          </section>
        </div>
      </div></div>
    `;
  }

  // 8. INTEGRATIONS (Bridges, Telegram, Mail, Webhooks)
  function viewIntegrations() {
    return `
      <div class="page"><div class="page-inner">
        <div class="page-head">
          <div><h1>${esc(tr("integrationsTitle"))}</h1><p class="muted">${esc(tr("integrationsSub"))}</p></div>
          <button class="btn sm" data-nav="machines" type="button">${svgIcon("monitor", 15)} ${esc(tr("mcDesktopsRemote"))}</button>
        </div>
        <div class="model-grid">
          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center"><h2>${esc(tr("mcBridges"))}</h2><span class="chip t-info">${state.bridges.length}</span></div>
            ${state.bridges.length ? state.bridges.map((b) => `<div class="kv"><span>${esc(`${tr("bridgeOrg")} ${String(b.destination_organization_id).slice(0, 8)}`)}</span><span class="chip ${b.enabled ? "t-ok" : "t-mute"}">${b.enabled ? tr("wiActive") : tr("wiDisabledWord")}</span></div>`).join("") : `<p class="muted small">${esc(tr("mcNoBridges"))}</p>`}
          </section>
          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center"><h2>${esc(tr("mcTelegram"))}</h2><span class="chip t-info">${state.telegramChannels.length}</span></div>
            ${state.telegramChannels.length ? state.telegramChannels.map((c) => `<div class="kv"><span>${esc(c.name || c.id)}</span><span class="chip ${c.enabled ? "t-ok" : "t-mute"}">${c.enabled ? tr("wiEnabledWord") : tr("wiDisabledWord")}</span></div>`).join("") : `<p class="muted small">${esc(tr("mcOffDefault"))}</p>`}
          </section>
          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center"><h2>${esc(tr("worldMailImap"))}</h2><span class="chip t-info">${state.mailRules.length}</span></div>
            ${state.mailRules.length ? state.mailRules.map((m) => `<div class="kv"><span style="overflow-wrap:anywhere">${esc(`${m.mailbox} · ${m.host}`)}</span><span class="chip ${m.enabled ? "t-ok" : "t-mute"}">${m.enabled ? tr("wiEnabledWord") : tr("wiDisabledWord")}</span></div>`).join("") : `<p class="muted small">${esc(tr("mcOffDefault"))}</p>`}
          </section>
          <section class="card section-card">
            <div style="display:flex;justify-content:space-between;align-items:center"><h2>${esc(tr("autoWebhooks"))}</h2><span class="chip t-info">${state.webhooks.length}</span></div>
            ${state.webhooks.length ? state.webhooks.map((w) => `<div class="kv"><span>${esc(w.name || w.id)}</span><span class="chip ${w.enabled ? "t-ok" : "t-mute"}">${w.enabled ? tr("wiEnabledWord") : tr("wiDisabledWord")}</span></div>`).join("") : `<p class="muted small">${esc(tr("mcOffDefault"))}</p>`}
          </section>
        </div>
      </div></div>
    `;
  }

  // 8B. NAMIZJA, ODDALJEN DOSTOP, STATISTIKE & VARNOSTNE KOPIJE (BACKUPS)
  const isAutoBackup = (b) => String(b.filename || "").startsWith("backup-auto-");
  function nextAutoBackup(backups) {
    const last = Math.max(0, ...backups.filter(isAutoBackup).map((b) => b.created_unix || 0));
    return last ? new Date((last + 7 * 86400) * 1000).toLocaleDateString() : "";
  }

  // Over HTTPS the desktop opens through this same address; on a plain HTTP network the direct
  // port is used, because the desktop cannot run without HTTPS.
  const secureOrigin = () => window.location.protocol === "https:";
  const directUrl = (c) => (c.url ? c.url.replace("://0.0.0.0:", `://${window.location.hostname}:`) + (c.web_path || "") : "");
  function desktopOpenHtml(c) {
    const button = (attributes, label) => `<button class="btn primary sm" ${attributes} data-vm-name="${esc(c.name)}" type="button">${label}</button>`;
    if (secureOrigin()) {
      return c.web_path
        ? button("data-desktop-open", tr("lxManage"))
        : button('data-vm-act="expose"', esc(tr("desktopExpose")));
    }
    const url = directUrl(c);
    return url
      ? `<a class="btn primary sm" href="${esc(url)}" target="_blank" rel="noopener noreferrer" style="text-decoration:none">${esc(tr("lxManage"))}</a>`
      : `<button class="btn primary sm" data-vm-act="start" data-vm-repair data-vm-name="${esc(c.name)}" type="button">${esc(tr("desktopRepair"))}</button>`;
  }
  // Only administrators are sent a desktop's sign-in.
  function desktopSignInHtml(c) {
    if (c.password) {
      return `<details><summary class="muted small" style="cursor:pointer">${esc(tr("desktopSignIn"))}</summary><p class="small" style="margin:6px 0 0;overflow-wrap:anywhere">${esc(tr("desktopUser"))} <code>${esc(c.username)}</code> · ${esc(tr("desktopPassword"))} <code>${esc(c.password)}</code> <button class="btn sm" data-copy-text="${esc(c.password)}" type="button">${esc(tr("desktopCopyPassword"))}</button></p></details>`;
    }
    if (c.has_password !== false) return "";
    // Over HTTPS an old desktop without a web path already offers the same restart.
    const fix = !state.desktopContainers.can_restart
      ? `<p class="small muted" style="margin:0">${esc(tr("desktopRecreate"))}</p>`
      : secureOrigin() && !c.web_path ? ""
      : `<div><button class="btn sm" data-vm-act="expose" data-vm-name="${esc(c.name)}" type="button">${esc(tr("desktopSetPassword"))}</button></div>`;
    return `<p class="small" role="alert" style="margin:0;color:var(--bad-ink)">${esc(tr("desktopNoPassword"))}</p>${fix}`;
  }
  async function openDesktop(name) {
    // The tab is opened at once, while the click still allows it, and filled after the ticket.
    const tab = window.open("about:blank", "_blank");
    try {
      // With credentials omitted the browser would drop the desktop cookie.
      await apiFetch(`/v1/orgs/${state.orgId}/desktop-containers/${name}/ticket`, { method: "POST", credentials: "same-origin" });
      const path = `/desktop/${name}/`;
      if (tab) { tab.opener = null; tab.location = path; } else window.location.assign(path);
    } catch (_) {
      if (tab) tab.close();
      showToast(tr("desktopOpenFailed"), "bad");
    }
  }

  function viewMachines() {
    const sandbox = sandboxState();
    const lm = state.localModelsStatus;
    const lmModels = (lm && Array.isArray(lm.models)) ? lm.models : [];
    const reqMatch = state.serverMetricsText.match(/botbook_http_requests_total[^\n]*\s+(\d+)/g) || [];
    const totalHttp = reqMatch.reduce((acc, line) => acc + Number((line.split(/\s+/).pop()) || 0), 0);
    const containers = (state.desktopContainers && Array.isArray(state.desktopContainers.containers)) ? state.desktopContainers.containers : [];
    const runningDesktops = containers.filter((c) => c.state === "running").length;
    const manage = state.desktopContainers.manage !== false;
    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div>
            <h1>${esc(tr("mcTitle"))}</h1>
            <p class="muted">${esc(tr("mcSub"))}</p>
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap">
            <button id="btn-create-backup" class="btn sm" type="button" ${state.token ? "" : "disabled"}>${svgIcon("plus", 15)} ${esc(tr("rmCreateBackup"))}</button>
            ${state.desktopContainers.enabled
              ? `<button id="btn-new-desktop-vm" class="btn primary sm" type="button">${svgIcon("plus", 16)} ${esc(tr("ixNewVm"))}</button>`
              : `<button id="btn-new-machine" class="btn primary sm" type="button">${svgIcon("plus", 16)} ${esc(tr("mcAddDesktop"))}</button>`}
          </div>
        </div>

        <div class="kpi-grid">
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("mcActive"))}</span><span class="kpi-value">${runningDesktops} / ${containers.length}</span><span class="kpi-sub">${state.desktopContainers.docker_reachable ? tr("mcRunnerReady") : tr("mcRunnerIdle")}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("ovAgentsProfiles"))}</span><span class="kpi-value">${state.agents.length} / ${state.profiles.length}</span><span class="kpi-sub">${esc(tr("ixDeptCount", { n: state.departments.length }))}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("mcHttp"))}</span><span class="kpi-value">${fmtNum(totalHttp)}</span><span class="kpi-sub">${esc(tr("mcTasksSessions", { tasks: state.tasks.length, sessions: state.sessions.length }))}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("mcBackups"))}</span><span class="kpi-value">${state.backups.length}</span><span class="kpi-sub">SQLite online backup</span></div>
        </div>

        <!-- UNIFIED VIRTUAL DESKTOPS + DIRECT 1-CLICK REMOTE SCREEN SHARING -->
        <section class="card" style="padding:20px;display:flex;flex-direction:column;gap:14px">
          <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:10px">
            <div>
              <h2>${esc(tr("mcVirtual"))}</h2>
              <p class="muted small">${tr("mcVirtualNote")}</p>
            </div>
            <span class="chip ${state.desktopContainers.docker_reachable ? "t-ok" : (state.desktopContainers.enabled ? "t-warn" : "t-mute")}">
              ${state.desktopContainers.docker_reachable ? tr("mcReady") : state.desktopContainers.enabled ? tr("mcRunnerDown") : tr("mcRunnerOff")}
            </span>
          </div>
          ${containers.length ? `
            <div class="model-grid">
              ${containers.map((c) => {
                const liveUrl = secureOrigin() ? "" : directUrl(c);
                const isRunning = c.state === "running";
                const isStarting = c.state === "starting";
                return `
                <div class="card desktop-card">
                  <div class="desktop-head">
                    <div style="display:flex;align-items:center;gap:8px;min-width:0">
                      <h3 style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(c.name.replace(/^botbook-desktop-/, ""))}</h3>
                      <span class="chip ${isRunning ? "t-ok" : (isStarting ? "t-warn" : "t-mute")}">
                        ${isStarting ? `<span class="spinner sm-spin"></span> ${esc(tr("pfStarting"))}` : (isRunning ? tr("mcActiveState") : esc(c.state))}
                      </span>
                    </div>
                    <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
                      ${!manage ? "" : isRunning
                        ? desktopOpenHtml(c)
                        : isStarting ? ""
                        : `<button class="btn primary sm" data-vm-act="start" data-vm-name="${esc(c.name)}" type="button">${esc(tr("mcStartBtn"))}</button>`}
                    </div>
                  </div>
                  ${isStarting && /Insufficient (cpu|memory)/.test(c.status) ? `<p class="small" role="alert" style="margin:0;color:var(--bad-ink)">${esc(tr("desktopNoCapacity"))}</p>` : ""}
                  ${manage && isRunning && !secureOrigin() && !liveUrl ? `<p class="small" role="alert" style="margin:0;color:var(--bad-ink)">${esc(tr("desktopNoAddress"))}</p>` : ""}
                  ${manage && isRunning && secureOrigin() && !c.web_path ? `<p class="small muted" style="margin:0">${esc(tr("desktopExposeHelp"))}</p>` : ""}
                  <div class="small muted">${esc(c.status)}${liveUrl && isRunning ? ` · <a href="${esc(liveUrl)}" target="_blank" rel="noopener noreferrer" class="mono" style="color:var(--primary)">${esc(liveUrl)}</a>` : ""}</div>
                  <div class="desktop-metrics">
                    <div class="desktop-metric"><span>CPU</span><b class="num">${esc(c.cpu_percent || "—")}</b></div>
                    <div class="desktop-metric"><span>RAM</span><b class="num">${esc(c.mem_usage || "—")}</b></div>
                    <div class="desktop-metric"><span>${esc(tr("mcNetwork"))}</span><b class="mono">${esc(c.net_io || "—")}</b></div>
                  </div>
                  ${manage ? desktopSignInHtml(c) : `<p class="small muted" style="margin:0">${esc(tr("desktopAdminOnly"))}</p>`}
                  <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
                    ${manage && isRunning ? `<button class="btn sm" data-vm-act="stop" data-vm-name="${esc(c.name)}" type="button">${esc(tr("mcStop"))}</button>` : ""}
                    ${manage ? `<button class="btn sm" data-vm-act="remove" data-vm-name="${esc(c.name)}" type="button">${esc(tr("mcDelete"))}</button>` : ""}
                    ${isRunning && liveUrl ? `<span class="muted small" style="font-size:11px;margin-left:auto">HTTPS KasmVNC (ob 1. obisku: Advanced → Proceed)</span>` : ""}
                  </div>
                  ${c.logs ? `
                    <details ${isStarting ? "open" : ""}>
                      <summary class="muted small" style="cursor:pointer">${esc(tr("mcLogs"))}</summary>
                      <pre style="margin:6px 0 0;padding:8px;background:#0F172A;color:#E2E8F0;border-radius:10px;font-size:11px;max-height:150px;overflow:auto;white-space:pre-wrap">${esc(c.logs)}</pre>
                    </details>
                  ` : ""}
                </div>
              `;
              }).join("")}
            </div>
          ` : `
            <div class="empty-state">
              <div class="empty-icon">${svgIcon("monitor", 28)}</div>
              <h3>${esc(tr("mcNoDesk"))}</h3>
              <p class="muted small" style="max-width:460px">${state.desktopContainers.enabled
                ? tr("mcNoDeskOn")
                : tr("mcNoDeskOff")}</p>
              ${state.desktopContainers.enabled ? `<button id="btn-new-desktop-vm" class="btn primary sm" type="button">${svgIcon("plus", 15)} ${esc(tr("mcCreateFirst"))}</button>` : ""}
            </div>
          `}
        </section>

        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
          <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px">
            <div>
              <h2>${esc(tr("mcBackupsTitle"))}</h2>
              <p class="muted small">${esc(tr("mcBackupsNote"))}</p>
            </div>
            <button id="btn-create-backup-2" class="btn primary sm" type="button" ${state.token ? "" : "disabled"}>${esc(tr("mcBackupNow"))}</button>
          </div>
          <p class="small muted">${esc(tr("autoBackupNote"))}${nextAutoBackup(state.backups) ? ` ${esc(tr("autoBackupNext"))}: <b>${esc(nextAutoBackup(state.backups))}</b>` : ""}</p>
          ${state.backups.length ? `<div class="scroll-list">${state.backups.map((b) => `
            <div class="kv">
              <div style="min-width:0"><b class="mono" style="overflow-wrap:anywhere">${esc(b.filename)}</b><div class="muted small">${b.created_unix ? new Date(b.created_unix * 1000).toLocaleString() : ""} · ${esc(tr(isAutoBackup(b) ? "autoBackupTag" : "manualBackupTag"))}</div></div>
              <span class="chip t-ok num">${Math.max(1, Math.round((b.size_bytes || 0) / 1024))} KB</span>
            </div>
          `).join("")}</div>` : `<p class="muted small">${esc(tr("mcNoBackups"))}</p>`}
        </section>

        <div class="two-col">
          <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:10px">
            <div style="display:flex;justify-content:space-between;align-items:center"><h2>${esc(tr("mcSandbox"))}</h2><span class="chip ${sandbox.chip}">${esc(sandbox.label)}</span></div>
            <div class="kv"><span class="muted">${esc(tr("wiKernel"))}</span><span class="mono">${esc(sandbox.detail)}</span></div>
            <div class="kv"><span class="muted">${esc(tr("mcMaxAgents"))}</span><b>${esc(state.runtimeCaps ? state.runtimeCaps.max_agents : "—")}</b></div>
          </section>

          <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:10px">
            <div style="display:flex;justify-content:space-between;align-items:center">
              <h2>${esc(tr("mcGpuServer"))}</h2>
              <span class="chip ${(lm && lm.reachable) || (state.ollamaRuntime && state.ollamaRuntime.state === "running") ? "t-ok" : "t-mute"}">${(lm && lm.reachable) || (state.ollamaRuntime && state.ollamaRuntime.state === "running") ? tr("wiActive") : tr("wiDisabledWord")}</span>
            </div>
            <div class="kv"><span class="muted">${esc(tr("mcAutoOff"))}</span><b>${esc((lm && lm.auto_unload_idle) || "5m")}</b></div>
            ${lmModels.map((m) => `<div class="kv"><span><b>${esc(m.display_name)}</b></span><span class="chip ${m.running ? "t-ok" : (m.pulling ? "t-warn" : (m.installed ? "t-info" : "t-mute"))}">${m.pulling ? tr("pfPulling", { pct: m.pull_percent || 0 }) : m.running ? tr("pfLoaded") : (m.installed ? tr("pfInstalledSleep") : tr("pfNotInstalled2"))}</span></div>`).join("")}
          </section>
        </div>

        ${state.remoteNodes.length ? `
          <details class="card" style="padding:14px 18px">
            <summary class="muted small" style="cursor:pointer;font-weight:600">${esc(tr("mcAdvanced", { n: state.remoteNodes.length }))}</summary>
            <div style="display:flex;flex-direction:column;gap:6px;margin-top:10px">
              ${state.remoteNodes.map((n) => `
                <div class="kv">
                  <div><b>${esc(n.label || tr("mcNode"))}</b> <span class="mono muted">${esc(String(n.id).slice(0, 8))}</span></div>
                  <div style="display:flex;gap:6px;align-items:center">
                    <span class="chip ${n.state === "approved" ? "t-ok" : "t-mute"}">${esc(n.state || "approved")}</span>
                    ${n.state === "approved" ? `<button class="btn sm" data-revoke-node="${esc(n.id)}" type="button">${esc(tr("mcRevokeNode"))}</button>` : ""}
                  </div>
                </div>
              `).join("")}
            </div>
          </details>
        ` : ""}
      </div></div>
    `;
  }

  // 8C. CUSTOM REACT DASHBOARD PER AGENT (Sandboxed null-origin iframe)
  function viewAgentDashboard() {
    const ag = state.agents.find((a) => a.id === state.dashboardAgentId) || state.agents[0];
    // Pinned so a reordered agent list cannot move an open editor to another agent.
    if (ag) state.dashboardAgentId = ag.id;
    if (ag && state.token && state.orgId && state.agentDashboardLoadedFor !== ag.id) {
      state.agentDashboardLoadedFor = ag.id;
      const token = state.token;
      const current = () => token === state.token && state.agentDashboardLoadedFor === ag.id;
      apiFetch(`/v1/orgs/${state.orgId}/agents/${ag.id}/dashboard`).then(({ data }) => {
        if (!current()) return;
        state.agentDashboardDoc = Object.assign({ title: "", enabled: false, code: "" }, data, { agentId: ag.id });
        if (state.view === "agent_dashboard") render();
      }).catch((err) => {
        if (!current()) return;
        // Not marked as loaded, so saving stays off and the next redraw tries again.
        state.agentDashboardLoadedFor = null;
        showToast(errText(err), "bad");
      });
    }
    const loaded = Boolean(ag) && state.agentDashboardDoc.agentId === ag.id;
    const doc = loaded ? state.agentDashboardDoc : { title: "", code: "" };
    const off = loaded ? "" : "disabled";
    const m = computeMetrics();
    const agentTasks = ag ? state.tasks.filter((t) => t.agentId === ag.id) : [];
    const code = doc.code || reactStarterTemplate();
    const payload = {
      orgName: state.orgName,
      agent: ag || { id: "none", name: "Agent", model: "—", status: "active" },
      tpm: m.tpm,
      tps: ag && ag.tps ? ag.tps : m.avgTps,
      usage5h: m.tokens5h,
      usage7d: m.tokens7d,
      tasks: agentTasks
    };
    const srcdoc = buildSandboxedReactHtml(code, payload);

    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div>
            <h1>${esc(tr("dbTitle"))}</h1>
            <p class="muted">${esc(tr("dbSub"))}</p>
          </div>
          <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
            <select id="dash-agent-select" class="input" style="width:auto;min-height:38px;padding:4px 10px">
              ${state.agents.map((a) => `<option value="${esc(a.id)}" ${ag && a.id === ag.id ? "selected" : ""}>${esc(a.name)} (${esc(a.model)})</option>`).join("")}
            </select>
            <button id="btn-dash-template" class="btn sm" type="button" ${off}>${esc(tr("dbTemplate"))}</button>
          </div>
        </div>

        <div class="dash-split">
          <section class="card" style="padding:14px;display:flex;flex-direction:column;gap:10px">
            <div style="display:flex;justify-content:space-between;align-items:center">
              <span class="eyebrow">${esc(tr("dbLive"))}</span>
              <span class="chip t-ok">${esc(ag ? ag.name : "Agent")}</span>
            </div>
            ${dashboardFrameHtml(srcdoc, "Custom React Dashboard")}
          </section>

          <section class="card" style="padding:14px;display:flex;flex-direction:column;gap:10px">
            <span class="eyebrow">${esc(tr("ixReactCode"))} (function App({ data }))</span>
            <form id="agent-dash-form" data-agent-id="${esc(ag ? ag.id : "")}" style="display:flex;flex-direction:column;gap:10px">
              <input id="dash-title" class="input" placeholder="${esc(tr("dbNameHint"))}" value="${esc(doc.title || (ag ? `${ag.name} Dashboard` : ""))}">
              <textarea id="dash-code" class="code-editor" spellcheck="false">${esc(code)}</textarea>
              <div style="display:flex;gap:8px;flex-wrap:wrap">
                <button id="btn-dash-preview" class="btn sm" type="button" ${off}>${esc(tr("dbRefreshPreview"))}</button>
                <button class="btn primary sm" type="submit" ${off}>${esc(tr("usSaveServer"))}</button>
              </div>
            </form>
          </section>
        </div>
      </div></div>
    `;
  }

  // Letta memory servers: who is linked, directly or through a department, and how strongly.
  const LETTA_RANK = { read: 1, read_write: 2 };
  function lettaReach(serverId) {
    const reach = new Map();
    const links = ((state.letta && state.letta.links) || []).filter((l) => l.server_id === serverId);
    const give = (id, access) => { if (!reach.has(id) || LETTA_RANK[access] > LETTA_RANK[reach.get(id)]) reach.set(id, access); };
    for (const l of links) {
      if (l.subject === "agent") give(l.subject_id, l.access);
      else for (const id of ((state.departments.find((d) => d.id === l.subject_id) || {}).agents || [])) give(id, l.access);
    }
    return reach;
  }
  function lettaAccessLabel(access) { return tr(access === "read_write" ? "lettaWrite" : "lettaRead"); }
  function lettaSectionHtml() {
    if (!state.letta) return "";
    const agentName = (id) => (state.agents.find((a) => a.id === id) || {}).name || String(id).slice(0, 8);
    const deptName = (id) => (state.departments.find((d) => d.id === id) || {}).name || String(id).slice(0, 8);
    const servers = state.letta.servers;
    return `
        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
          <h2>${esc(tr("lettaSection"))} (${servers.length})</h2>
          <p class="muted small">${esc(tr("lettaIntro"))}</p>
          ${servers.length ? servers.map((s) => {
            const direct = state.letta.links.filter((l) => l.server_id === s.id);
            return `
              <div class="card" style="padding:12px;background:#F9FAFF;display:flex;flex-direction:column;gap:6px">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px">
                  <b class="icon-line">${svgIcon("book", 16)} ${esc(s.name)}</b>
                  <span class="chip ${s.has_key ? "t-ok" : "t-mute"}">${esc(tr(s.has_key ? "lettaKeySet" : "lettaKeyNone"))}</span>
                </div>
                <div class="mono small muted" style="overflow-wrap:anywhere">${esc(s.base_url)}</div>
                <div style="display:flex;gap:4px;flex-wrap:wrap">
                  ${direct.map((l) => `<span class="chip ${l.subject === "agent" ? "t-info" : "t-mute"}">${esc(l.subject === "agent" ? agentName(l.subject_id) : deptName(l.subject_id))} · ${esc(lettaAccessLabel(l.access))}</span>`).join("")}
                  ${direct.length ? "" : `<span class="small muted">${esc(tr("lettaNobody"))}</span>`}
                </div>
                ${direct.length ? `<div class="small muted">${lettaReach(s.id).size} ${esc(tr("lettaReach"))}</div>` : ""}
                <div style="display:flex;gap:6px;margin-top:4px;flex-wrap:wrap">
                  <button class="btn sm" data-letta-links="${esc(s.id)}" type="button">${esc(tr("lettaLinks"))}</button>
                  <button class="btn sm" data-letta-edit="${esc(s.id)}" type="button">${esc(tr("lettaEdit"))}</button>
                  <button class="btn sm" data-letta-del="${esc(s.id)}" type="button">${esc(tr("lettaRemove"))}</button>
                </div>
              </div>`;
          }).join("") : `<p class="muted small">${esc(tr("lettaNone"))}</p>`}
          <form id="letta-create-form" style="display:flex;flex-direction:column;gap:8px;padding-top:10px;border-top:1px solid var(--border-soft)">
            <span class="eyebrow">${esc(tr("lettaAdd"))}</span>
            <input id="lt-name" aria-label="${esc(tr("lettaName"))}" class="input" required maxlength="100" placeholder="${esc(tr("lettaName"))}">
            <input id="lt-url" aria-label="${esc(tr("lettaUrl"))}" class="input mono" required type="url" placeholder="${esc(tr("lettaUrl"))}">
            <input id="lt-key" aria-label="${esc(tr("lettaKeyNew"))}" class="input mono" type="password" autocomplete="off" placeholder="${esc(tr("lettaKeyNew"))}">
            <div><button class="btn primary sm" type="submit">${esc(tr("lettaCreate"))}</button></div>
          </form>
        </section>`;
  }

  function lettaEditModalHtml(server) {
    return `
      <div class="modal-head"><h2>${esc(tr("lettaEdit"))}: ${esc(server.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="letta-edit-form" data-letta-id="${esc(server.id)}" class="modal-body">
        <input id="le-name" aria-label="${esc(tr("lettaName"))}" class="input" required maxlength="100" value="${esc(server.name)}">
        <input id="le-url" aria-label="${esc(tr("lettaUrl"))}" class="input mono" required type="url" value="${esc(server.base_url)}">
        <input id="le-key" aria-label="${esc(tr("lettaKeyReplace"))}" class="input mono" type="password" autocomplete="off" placeholder="${esc(tr("lettaKeyReplace"))}">
        ${server.has_key ? `<label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="le-clear"> ${esc(tr("lettaKeyClear"))}</label>` : ""}
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>`;
  }

  // One row per agent and department: none, read or read and write for this server.
  function lettaLinksModalHtml(server) {
    const current = new Map(state.letta.links.filter((l) => l.server_id === server.id).map((l) => [`${l.subject}:${l.subject_id}`, l.access]));
    const row = (kind, id, name) => {
      const have = current.get(`${kind}:${id}`) || "";
      return `<label style="display:flex;align-items:center;justify-content:space-between;gap:8px"><span>${esc(name)}</span>
        <select class="input" style="width:auto" data-letta-kind="${kind}" data-letta-subject="${esc(id)}" aria-label="${esc(name)}">
          <option value="" ${have === "" ? "selected" : ""}>${esc(tr("lettaNoAccess"))}</option>
          <option value="read" ${have === "read" ? "selected" : ""}>${esc(tr("lettaRead"))}</option>
          <option value="read_write" ${have === "read_write" ? "selected" : ""}>${esc(tr("lettaWrite"))}</option>
        </select></label>`;
    };
    return `
      <div class="modal-head"><h2>${esc(tr("lettaLinks"))}: ${esc(server.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="letta-links-form" data-letta-id="${esc(server.id)}" class="modal-body">
        <div><span class="eyebrow">${esc(tr("lettaAgents"))}</span><div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">${state.agents.map((a) => row("agent", a.id, a.name)).join("")}</div></div>
        ${state.departments.length ? `<div><span class="eyebrow">${esc(tr("lettaDepartments"))}</span><div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">${state.departments.map((d) => row("department", d.id, d.name)).join("")}</div></div>` : ""}
        <p class="muted small" style="margin:0">${esc(tr("lettaStrongest"))}</p>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>`;
  }

  // Plugins for Claude Code and Codex: a record only. Reach = agents linked directly or through a department.
  const PLUGIN_PROVIDERS = { claude_code: "Claude Code", codex: "Codex" };
  function pluginReach(pluginId) {
    const reach = new Set();
    for (const l of ((state.plugins && state.plugins.links) || []).filter((x) => x.plugin_id === pluginId)) {
      if (l.subject === "agent") reach.add(l.subject_id);
      else for (const id of ((state.departments.find((d) => d.id === l.subject_id) || {}).agents || [])) reach.add(id);
    }
    return reach;
  }
  function pluginProviderOptions(selected) {
    return Object.entries(PLUGIN_PROVIDERS).map(([key, label]) => `<option value="${key}" ${key === selected ? "selected" : ""}>${esc(label)}</option>`).join("");
  }
  function pluginSectionHtml() {
    if (!state.plugins) return "";
    const agentName = (id) => (state.agents.find((a) => a.id === id) || {}).name || String(id).slice(0, 8);
    const deptName = (id) => (state.departments.find((d) => d.id === id) || {}).name || String(id).slice(0, 8);
    const plugins = state.plugins.plugins;
    return `
        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
          <h2>${esc(tr("pluginSection"))} (${plugins.length})</h2>
          <p class="muted small">${esc(tr("pluginIntro"))}</p>
          ${plugins.length ? plugins.map((p) => {
            const direct = state.plugins.links.filter((l) => l.plugin_id === p.id);
            return `
              <div class="card" style="padding:12px;background:#F9FAFF;display:flex;flex-direction:column;gap:6px">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px">
                  <b class="icon-line">${svgIcon("book", 16)} ${esc(p.name)}</b>
                  <span style="display:flex;gap:4px"><span class="chip t-info">${esc(PLUGIN_PROVIDERS[p.provider] || p.provider)}</span><span class="chip ${p.enabled ? "t-ok" : "t-mute"}">${esc(tr(p.enabled ? "pluginOn" : "pluginOff"))}</span></span>
                </div>
                <div class="mono small muted" style="overflow-wrap:anywhere">${esc(p.source)}</div>
                ${p.note ? `<div class="small muted">${esc(p.note)}</div>` : ""}
                <div style="display:flex;gap:4px;flex-wrap:wrap">
                  ${direct.map((l) => `<span class="chip ${l.subject === "agent" ? "t-info" : "t-mute"}">${esc(l.subject === "agent" ? agentName(l.subject_id) : deptName(l.subject_id))}</span>`).join("")}
                  ${direct.length ? "" : `<span class="small muted">${esc(tr("pluginNobody"))}</span>`}
                </div>
                ${direct.length ? `<div class="small muted">${pluginReach(p.id).size} ${esc(tr("pluginReach"))}</div>` : ""}
                <div style="display:flex;gap:6px;margin-top:4px;flex-wrap:wrap">
                  <button class="btn sm" data-plugin-toggle="${esc(p.id)}" type="button">${esc(tr(p.enabled ? "pluginTurnOff" : "pluginTurnOn"))}</button>
                  <button class="btn sm" data-plugin-links="${esc(p.id)}" type="button">${esc(tr("pluginLinks"))}</button>
                  <button class="btn sm" data-plugin-edit="${esc(p.id)}" type="button">${esc(tr("pluginEdit"))}</button>
                  <button class="btn sm" data-plugin-del="${esc(p.id)}" type="button">${esc(tr("pluginRemove"))}</button>
                </div>
              </div>`;
          }).join("") : `<p class="muted small">${esc(tr("pluginNone"))}</p>`}
          <form id="plugin-create-form" style="display:flex;flex-direction:column;gap:8px;padding-top:10px;border-top:1px solid var(--border-soft)">
            <span class="eyebrow">${esc(tr("pluginAdd"))}</span>
            <input id="pl-name" aria-label="${esc(tr("pluginName"))}" class="input" required maxlength="100" placeholder="${esc(tr("pluginName"))}">
            <select id="pl-provider" aria-label="${esc(tr("pluginProvider"))}" class="input">${pluginProviderOptions("claude_code")}</select>
            <input id="pl-source" aria-label="${esc(tr("pluginSource"))}" class="input mono" required maxlength="512" placeholder="${esc(tr("pluginSource"))}">
            <input id="pl-note" aria-label="${esc(tr("pluginNote"))}" class="input" maxlength="500" placeholder="${esc(tr("pluginNote"))}">
            <div><button class="btn primary sm" type="submit">${esc(tr("pluginCreate"))}</button></div>
          </form>
        </section>`;
  }

  function pluginEditModalHtml(plugin) {
    return `
      <div class="modal-head"><h2>${esc(tr("pluginEdit"))}: ${esc(plugin.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="plugin-edit-form" data-plugin-id="${esc(plugin.id)}" class="modal-body">
        <input id="pe-name" aria-label="${esc(tr("pluginName"))}" class="input" required maxlength="100" value="${esc(plugin.name)}">
        <select id="pe-provider" aria-label="${esc(tr("pluginProvider"))}" class="input">${pluginProviderOptions(plugin.provider)}</select>
        <input id="pe-source" aria-label="${esc(tr("pluginSource"))}" class="input mono" required maxlength="512" value="${esc(plugin.source)}">
        <input id="pe-note" aria-label="${esc(tr("pluginNote"))}" class="input" maxlength="500" value="${esc(plugin.note)}">
        <label style="display:flex;align-items:center;gap:6px"><input type="checkbox" id="pe-enabled" ${plugin.enabled ? "checked" : ""}> ${esc(tr("pluginEnabled"))}</label>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>`;
  }

  // One checkbox per agent and department for this plugin.
  function pluginLinksModalHtml(plugin) {
    const current = new Set(state.plugins.links.filter((l) => l.plugin_id === plugin.id).map((l) => `${l.subject}:${l.subject_id}`));
    const row = (kind, id, name) => `<label style="display:flex;align-items:center;gap:8px"><input type="checkbox" data-plugin-kind="${kind}" data-plugin-subject="${esc(id)}" ${current.has(`${kind}:${id}`) ? "checked" : ""}> <span>${esc(name)}</span></label>`;
    return `
      <div class="modal-head"><h2>${esc(tr("pluginLinks"))}: ${esc(plugin.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="plugin-links-form" data-plugin-id="${esc(plugin.id)}" class="modal-body">
        <div><span class="eyebrow">${esc(tr("pluginAgents"))}</span><div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">${state.agents.map((a) => row("agent", a.id, a.name)).join("")}</div></div>
        ${state.departments.length ? `<div><span class="eyebrow">${esc(tr("pluginDepartments"))}</span><div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">${state.departments.map((d) => row("department", d.id, d.name)).join("")}</div></div>` : ""}
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>`;
  }

  // 9. SECURITY & PREFERENCES
  function viewVaultsCatalog() {
    const vaults = (state.vaultsState && state.vaultsState.vaults) || [];
    const uSkill = state.vaultsState && state.vaultsState.universal_skill;
    const items = state.catalogItems || [];
    const agentName = (id) => (state.agents.find((a) => a.id === id) || {}).name || String(id).slice(0, 8);
    const deptName = (id) => (state.departments.find((d) => d.id === id) || {}).name || String(id).slice(0, 8);
    return `
      <div class="page"><div class="page-inner">
        <div>
          <h1>${esc(tr("vtTitle"))}</h1>
          <p class="muted">${esc(tr("vtSub"))}</p>
        </div>

        <div class="two-col">
          <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap">
              <h2>${esc(tr("vaultSection"))} (${vaults.length})</h2>
            </div>
            ${vaults.length ? vaults.map((v) => `
              <div class="card" style="padding:12px;background:#F9FAFF;display:flex;flex-direction:column;gap:6px">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px">
                  <b class="icon-line">${svgIcon("book", 16)} ${esc(v.name)}</b>
                  <span class="chip ${v.access_mode === "read_only" ? "t-warn" : "t-ok"}">${v.access_mode === "read_only" ? tr("vtReadOnly") : tr("vtReadWrite")}</span>
                </div>
                <div class="mono small muted" style="overflow-wrap:anywhere">${esc(v.path)}</div>
                ${v.description ? `<div class="small muted">${esc(v.description)}</div>` : ""}
                <div style="display:flex;gap:4px;flex-wrap:wrap">
                  ${(v.assigned_agent_ids || []).map((id) => `<span class="chip t-info">${esc(agentName(id))}</span>`).join("")}
                  ${(v.assigned_department_ids || []).map((id) => `<span class="chip t-mute">${esc(deptName(id))}</span>`).join("")}
                  ${(!v.assigned_agent_ids?.length && !v.assigned_department_ids?.length) ? `<span class="small muted">${esc(tr("vtNotAssigned"))}</span>` : ""}
                </div>
                <div style="display:flex;gap:6px;margin-top:4px">
                  <button class="btn sm" data-edit-vault="${esc(v.id)}" type="button">${esc(tr("vtEditAccess"))}</button>
                  <button class="btn sm" data-del-vault="${esc(v.id)}" type="button">${esc(tr("seRemove"))}</button>
                </div>
              </div>
            `).join("") : `<p class="muted small">${tr("vtNoVaults")}</p>`}

            <form id="vault-create-form" style="display:flex;flex-direction:column;gap:8px;padding-top:10px;border-top:1px solid var(--border-soft)">
              <span class="eyebrow">${esc(tr("vtNewVault"))}</span>
              <input id="vf-name" aria-label="${esc(tr("vtVaultNameAria"))}" class="input" required placeholder="${esc(tr("vtVaultNameHint"))}">
              <input id="vf-path" aria-label="${esc(tr("vtPathAria"))}" class="input mono" placeholder="${esc(tr("vtPathHint"))}">
              <input id="vf-desc" aria-label="${esc(tr("vtDescAria"))}" class="input" placeholder="${esc(tr("vtDescHint"))}">
              <select id="vf-mode" aria-label="${esc(tr("vtModeAria"))}" class="input">
                <option value="read_write">${esc(tr("vtOptRw"))}</option>
                <option value="read_only">${esc(tr("vtOptRo"))}</option>
              </select>
              <button class="btn primary sm" type="submit">${esc(tr("vtCreate"))}</button>
            </form>
          </section>

          <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
            <h2>${esc(tr("vtUniSkill"))}</h2>
            <p class="muted small">${tr("vtUniNote")}</p>
            ${uSkill ? `
              <div class="card" style="padding:12px;background:#F9FAFF;display:flex;flex-direction:column;gap:6px">
                <div style="display:flex;justify-content:space-between;align-items:center">
                  <b>${esc(uSkill.name)}</b>
                  <span class="chip t-ok">${esc(uSkill.filename)}</span>
                </div>
                <pre style="margin:0;padding:8px;background:#fff;border:1px solid var(--border-soft);border-radius:8px;font-size:11px;max-height:180px;overflow:auto;white-space:pre-wrap">${esc(uSkill.content.slice(0, 1200))}${uSkill.content.length > 1200 ? "\n…" : ""}</pre>
              </div>
            ` : `<div class="chip t-mute">${esc(tr("vtUniNone"))}</div>`}
            <form id="obsidian-skill-form" style="display:flex;flex-direction:column;gap:8px;padding-top:8px;border-top:1px solid var(--border-soft)">
              <input id="os-name" aria-label="${esc(tr("vtSkillNameAria"))}" class="input" required value="${esc(uSkill ? uSkill.name : tr("vtUniSkill"))}" placeholder="${esc(tr("vtSkillNameHint"))}">
              <input id="os-file" aria-label="${esc(tr("vtSkillFileAria"))}" class="input" type="file" accept=".md,.txt,.markdown">
              <textarea id="os-content" aria-label="${esc(tr("vtSkillContentAria"))}" class="input mono" rows="4" placeholder="${esc(tr("vtSkillContentHint"))}">${esc(uSkill ? uSkill.content : "")}</textarea>
              <button class="btn primary sm" type="submit">${esc(tr("vtSaveUni"))}</button>
            </form>
          </section>
        </div>

        ${lettaSectionHtml()}
        ${pluginSectionHtml()}

        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
          <h2>${esc(tr("ixLibrary"))} (${items.length})</h2>
          <p class="muted small">${esc(tr("vtLibNote"))}</p>
          <div class="model-grid">
            ${items.length ? items.map((it) => `
              <div class="card" style="padding:14px;display:flex;flex-direction:column;gap:8px">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
                  <b>${esc(it.name)}</b>
                  <span class="chip ${it.kind === "plugin" ? "t-info" : "t-ok"}">${esc(it.kind)}</span>
                </div>
                ${it.description ? `<div class="small muted">${esc(it.description)}</div>` : ""}
                <div class="small muted">${tr("vtAddedBy", { name: esc(personName(it.created_by)) })}</div>
                <div style="display:flex;gap:4px;flex-wrap:wrap">
                  ${(it.assigned_agent_ids || []).map((id) => `<span class="chip t-info">${esc(agentName(id))}</span>`).join("")}
                  ${(it.assigned_department_ids || []).map((id) => `<span class="chip t-mute">${esc(deptName(id))}</span>`).join("")}
                </div>
                <div style="display:flex;gap:6px;margin-top:auto">
                  <button class="btn sm" data-edit-catalog="${esc(it.id)}" type="button">${esc(tr("vtAssign"))}</button>
                  <button class="btn sm" data-del-catalog="${esc(it.id)}" type="button">${esc(tr("seRemove"))}</button>
                </div>
              </div>
            `).join("") : `<p class="muted small">${esc(tr("vtLibEmpty"))}</p>`}
          </div>

          <form id="catalog-create-form" style="display:flex;flex-direction:column;gap:8px;padding-top:12px;border-top:1px solid var(--border-soft)">
            <span class="eyebrow">${esc(tr("vtAddUni"))}</span>
            <div style="display:flex;gap:8px;flex-wrap:wrap">
              <select id="cat-kind" aria-label="${esc(tr("vtKindAria"))}" class="input" style="width:160px">
                <option value="skill">${esc(tr("vtOptSkill"))}</option>
                <option value="plugin">${esc(tr("vtOptPlugin"))}</option>
              </select>
              <input id="cat-name" aria-label="${esc(tr("vtNameAria"))}" class="input" required placeholder="${esc(tr("vtNameHint"))}" style="flex:1;min-width:200px">
            </div>
            <input id="cat-desc" aria-label="${esc(tr("vtDescAria2"))}" class="input" placeholder="${esc(tr("vtDescHint2"))}">
            <input id="cat-file" aria-label="${esc(tr("vtFileAria"))}" class="input" type="file" accept=".md,.txt,.json,.yaml,.yml">
            <textarea id="cat-content" aria-label="${esc(tr("vtContentAria"))}" class="input mono" rows="4" placeholder="${esc(tr("vtContentHint"))}"></textarea>
            <div><button class="btn primary sm" type="submit">${esc(tr("vtAddLib"))}</button></div>
          </form>
        </section>
      </div></div>
    `;
  }

  // The server also lists revoked and expired tokens.
  // shortcut: its page of 100 includes them, filter in the store if active tokens ever fall off it.
  const activeTokens = () => state.tokens.filter((t) => !t.revoked && t.expires_at > Date.now() / 1000);

  function viewSecurity() {
    return `
      <div class="page"><div class="page-inner">
        <div><h1>${esc(tr("securityTitle"))}</h1><p class="muted">${esc(tr("securitySub"))}</p></div>
        <div class="two-col">
          <section class="card" style="padding:20px;display:flex;flex-direction:column;gap:14px">
              <div class="kv"><span class="muted">${esc(tr("stateLbl"))}</span><span class="chip t-ok">${esc(tr("liveBadge"))}</span></div>
              <div class="kv"><span class="muted">${esc(tr("seOrg"))}</span><span class="mono">${esc(state.orgId)}</span></div>
              <div class="kv"><span class="muted">${esc(tr("seRole"))}</span><span>${esc(state.roleLabel)}</span></div>
              <div><button id="btn-logout" class="btn" type="button">${esc(tr("logout"))}</button></div>
          </section>

          <section class="card section-card">
            <h2>${esc(tr("seMainSettings"))}</h2>
            <div>
              <label class="eyebrow" for="main-agent-select">${esc(tr("seDefaultAgent"))}</label>
              <select id="main-agent-select" class="input">
                ${state.agents.map((a) => `<option value="${esc(a.id)}" ${(state.mainChatAgentId ? a.id === state.mainChatAgentId : a === state.agents[0]) ? "selected" : ""}>${esc(a.name)} (${esc(a.model)})</option>`).join("")}
              </select>
            </div>
            <form id="prefs-form" style="display:flex;flex-direction:column;gap:10px">
              <div>
                <label class="eyebrow" for="pref-lang">${esc(tr("seAnswerLang"))}</label>
                <select id="pref-lang" class="input">
                  <option value="auto" ${state.preferences.preferred_language === "auto" ? "selected" : ""}>Auto</option>
                  <option value="sl" ${state.preferences.preferred_language === "sl" ? "selected" : ""}>${esc(tr("seLangSl"))}</option>
                  <option value="en" ${state.preferences.preferred_language === "en" ? "selected" : ""}>English (en)</option>
                </select>
              </div>
              <div>
                <label class="eyebrow" for="pref-detail">${esc(tr("seDetail"))}</label>
                <select id="pref-detail" class="input">
                  <option value="auto" ${state.preferences.response_detail === "auto" ? "selected" : ""}>Auto</option>
                  <option value="brief" ${state.preferences.response_detail === "brief" ? "selected" : ""}>${esc(tr("seBrief"))}</option>
                  <option value="balanced" ${state.preferences.response_detail === "balanced" ? "selected" : ""}>${esc(tr("seBalanced"))}</option>
                  <option value="detailed" ${state.preferences.response_detail === "detailed" ? "selected" : ""}>${esc(tr("seDetailed"))}</option>
                </select>
              </div>
              <div><button class="btn primary sm" type="submit" ${state.token ? "" : "disabled"}>${esc(tr("seSave"))}</button></div>
            </form>
          </section>
        </div>

        ${state.token ? `
          <div class="two-col">
            <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap">
                <h2>${esc(tr("ixPasskey2fa"))} (Touch ID / Face ID / YubiKey)</h2>
                <button id="btn-add-passkey" class="btn primary sm" type="button">${svgIcon("plus", 14)} ${esc(tr("seAddPasskey"))}</button>
              </div>
              ${!window.isSecureContext ? `<div class="chip t-warn" style="white-space:normal">${esc(tr("seHttpNote"))}</div>` : ""}
              ${state.passkeys.length ? state.passkeys.map((k) => `
                <div class="kv">
                  <div>
                    <b>${esc(k.label)}</b>
                    <div class="small muted mono">${esc(k.id.slice(0, 18))}…</div>
                  </div>
                  <button class="btn sm" data-delete-passkey="${esc(k.id)}" type="button">${esc(tr("seRemove"))}</button>
                </div>
              `).join("") : `<p class="muted small">${tr("seNoPasskey")}</p>`}
              <p class="muted small">${esc(tr("passkeyReauth"))}</p>
              <div style="display:flex;gap:8px;flex-wrap:wrap">
                <input id="passkey-pass" class="input" type="password" autocomplete="current-password" aria-label="${esc(tr("passkeyPassword"))}" placeholder="${esc(tr("passkeyPassword"))}" style="flex:1;min-width:180px">
                <input id="passkey-code" class="input mono" autocomplete="one-time-code" aria-label="${esc(tr("passkeyCode"))}" placeholder="${esc(tr("passkeyCode"))}" style="flex:1;min-width:180px">
              </div>
            </section>

            <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
              <h2>${esc(tr("seTotpTitle"))}</h2>
              <p class="muted small">${esc(tr("seTotpNote"))}</p>
              ${state.totpEnrollment ? `
                <div class="card" style="padding:12px;background:#F9FAFF;display:flex;flex-direction:column;gap:8px">
                  <div class="small">${tr("seSecretKey")}</div>
                  <code class="mono" style="word-break:break-all;font-size:12px">${esc(state.totpEnrollment.secret)}</code>
                  <input id="totp-confirm-pass" class="input" type="password" placeholder="${esc(tr("seYourPassword"))}">
                  <input id="totp-confirm-code" class="input mono" inputmode="numeric" placeholder="${esc(tr("seSixDigit"))}">
                  <button id="btn-totp-confirm" class="btn primary sm" type="button">${esc(tr("seTotpConfirm"))}</button>
                </div>
              ` : `
                <div style="display:flex;gap:8px;flex-wrap:wrap">
                  <input id="totp-enroll-pass" class="input" type="password" placeholder="${esc(tr("seTotpPass"))}" style="flex:1;min-width:180px">
                  <button id="btn-totp-enroll" class="btn sm" type="button">${esc(tr("seTotpOn"))}</button>
                </div>
              `}
            </section>
          </div>

          <div class="two-col">
            <section class="card section-card">
              <h2>${esc(tr("seUsers"))}</h2>
              ${state.users.length ? state.users.map((u) => {
                const elevated = u.role === "owner" || u.role === "admin";
                const rights = state.access && state.access.users.find((r) => r.username === (u.username || u.name));
                return `
                <div class="kv">
                  <b style="overflow-wrap:anywhere">${esc(u.username || u.name)}</b>
                  <span style="display:flex;gap:6px;align-items:center">
                    <span class="chip ${elevated ? "t-info" : "t-mute"}">${esc(u.role)}</span>
                    ${rights && !elevated ? `<button class="btn sm" data-user-access="${esc(rights.user_id)}" type="button">${esc(tr("userRights"))}</button>` : ""}
                  </span>
                </div>
              `; }).join("") : `<p class="muted small">${esc(tr("seNoUsers"))}</p>`}
              <p class="muted small" style="margin:0">${esc(tr("userUnrestricted"))}</p>
              <form id="add-user-form" style="display:flex;flex-direction:column;gap:8px;padding-top:8px;border-top:1px solid var(--border-soft)">
                <span class="eyebrow">${esc(tr("seAddUserTitle"))}</span>
                <input id="nu-name" class="input" required placeholder="${esc(tr("seUserHint"))}">
                <input id="nu-pass" class="input" type="password" minlength="12" required placeholder="${esc(tr("sePassHint"))}">
                <div style="display:flex;gap:8px;flex-wrap:wrap">
                  <select id="nu-role" class="input" style="flex:1">
                    <option value="member">${esc(tr("seRoleMember"))}</option>
                    <option value="admin">${esc(tr("seRoleAdmin"))}</option>
                    <option value="reader">${esc(tr("seRoleReader"))}</option>
                    <option value="guest">${esc(tr("seRoleGuest"))}</option>
                  </select>
                  <select id="nu-scope" class="input" style="flex:1">
                    <option value="write">${esc(tr("seScopeWrite"))}</option>
                    <option value="admin">${esc(tr("seScopeAdmin"))}</option>
                    <option value="read">${esc(tr("seScopeRead"))}</option>
                  </select>
                </div>
                <button class="btn primary sm" type="submit">${esc(tr("seAddUser"))}</button>
              </form>
            </section>

            <section class="card section-card">
              <h2>${esc(tr("seTokens"))} <span class="muted num">${activeTokens().length}</span></h2>
              ${activeTokens().length ? `<div class="scroll-list" tabindex="0" role="region" aria-label="${esc(tr("seTokens"))}">${activeTokens().map((tk) => `
                <div class="kv">
                  <div><span class="mono">${esc(String(tk.id).slice(0, 12))}…</span> <span class="chip t-mute">${esc(tk.scope || "")}</span></div>
                  <button class="btn sm" data-revoke-token="${esc(tk.id)}" type="button">${esc(tr("seRevoke"))}</button>
                </div>
              `).join("")}</div>` : `<p class="muted small">${esc(tr("seNoTokens"))}</p>`}
            </section>
          </div>
        ` : ""}
        ${state.token && state.actor && ["owner", "admin"].includes(state.actor.role) ? `
          <section class="card section-card">
            <h2>${esc(tr("trashTitle"))}</h2>
            <p class="muted" style="margin:0">${esc(tr("trashHelp"))}</p>
            ${state.trash.length ? state.trash.map((a) => `
              <div class="kv"><div>${esc(a.name)} <span class="muted small">${esc(new Date(a.removed_at * 1000).toLocaleString())}</span></div>
              <button class="btn sm" data-trash-restore="${esc(a.id)}" type="button">${esc(tr("trashRestore"))}</button></div>`).join("") : `<p class="muted small">${esc(tr("trashEmpty"))}</p>`}
            <div><button id="btn-trash-group" class="btn" type="button">${esc(tr("trashGroup"))}</button></div>
            <p class="muted small" style="margin:0">${esc(tr("trashFreshNote"))}</p>
          </section>
        ` : ""}
        ${state.token && state.actor && state.actor.role === "owner" ? `
          <section class="card section-card">
            <h2>${esc(tr("freshStart"))}</h2>
            <p class="muted" style="margin:0">${esc(tr("freshStartHelp"))}</p>
            <div><button id="btn-fresh-start" class="btn" type="button">${esc(tr("freshStart"))}</button></div>
          </section>
        ` : ""}
      </div></div>
    `;
  }

  async function loadTrash() {
    if (!state.token || !state.orgId) return;
    const list = await safeGet(`/v1/orgs/${state.orgId}/trash/agents`, []);
    state.trash = Array.isArray(list) ? list : [];
    if (state.view === "security") render();
  }

  function trashGroupModalHtml() {
    const agents = state.agents.filter((a) => a.name !== "lead");
    return `<div class="modal-head"><h2>${esc(tr("trashGroup"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="trash-group-form" class="modal-body">
        <p style="margin:0">${esc(tr("trashGroupHelp"))}</p>
        ${agents.length ? agents.map((a) => `<label style="display:flex;gap:8px;align-items:center"><input type="checkbox" name="agent" value="${esc(a.id)}"> ${esc(a.name)}</label>`).join("") : `<p class="muted">${esc(tr("trashGroupNone"))}</p>`}
        <label for="trash-group-word">${esc(tr("trashGroupWord"))}</label>
        <input id="trash-group-word" class="input" name="confirm" autocomplete="off" required>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0"><button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button><button class="btn primary" type="submit">${esc(tr("trashGroupDo"))}</button></div>
      </form>`;
  }

  async function submitTrashGroup(form) {
    if (form.querySelector('[name="confirm"]').value.trim() !== tr("planWord")) { showToast(tr("trashGroupWord"), "bad"); return; }
    const picked = Array.from(form.querySelectorAll('[name="agent"]:checked')).map((el) => el.value);
    const restore = setButtonBusy(form.querySelector('[type="submit"]'), tr("trashGroupDo"));
    let done = 0; const failed = [];
    for (const id of picked) {
      const agent = state.agents.find((a) => a.id === id);
      if (!agent) continue;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${id}/remove`, { method: "POST", body: { confirm_name: agent.name } });
        done += 1;
      } catch (err) { failed.push(`${agent.name}: ${err.status === 409 ? "dela" : errText(err)}`); }
    }
    restore();
    closeModal();
    state.selectedWorldNode = "";
    showToast(`${tr("trashGroupDone")}: ${done}${failed.length ? ` · ${tr("trashGroupFailed")}: ${failed.join(", ")}` : ""}`, failed.length ? "bad" : "ok");
    await refreshFromApi();
    await loadTrash();
  }

  function freshStartModalHtml() {
    return `<div class="modal-head"><h2>${esc(tr("freshStart"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="fresh-start-form" class="modal-body">
        <p style="margin:0">${esc(tr("freshStartHelp"))}</p>
        <p class="muted" style="margin:0">${esc(tr("freshStartBackup"))}</p>
        <label for="fresh-start-name">${esc(tr("freshStartType"))}: <b>${esc(state.orgName)}</b></label>
        <input id="fresh-start-name" class="input" name="confirm" autocomplete="off" required>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0"><button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button><button class="btn primary" type="submit">${esc(tr("freshStartDo"))}</button></div>
      </form>`;
  }

  async function submitFreshStart(form) {
    const restore = setButtonBusy(form.querySelector('[type="submit"]'), tr("freshStartDo"));
    try {
      const res = await apiFetch(`/v1/orgs/${state.orgId}/fresh-start`, { method: "POST", body: { confirm_name: form.querySelector('[name="confirm"]').value } });
      try { localStorage.removeItem("botbook_main_agent_id"); } catch (_) {}
      closeModal();
      const left = res.data.folders_left ? ` · ${tr("freshStartFolders")}: ${res.data.folders_left}` : "";
      showToast(`${tr("freshStartDone")}: ${res.data.backup}${left}`, left ? "bad" : "ok");
      // Every list and selection refers to things which are gone.
      setTimeout(() => window.location.reload(), 4000);
    } catch (err) {
      restore();
      showToast(err.status === 409 ? tr("freshStartBusy") : err.status === 400 ? tr("freshStartName") : errText(err), "bad");
    }
  }

  // MODALS
  // Shared by every action which removes or revokes something, so none runs on a single click.
  function confirmDestructive(key, name) {
    return window.confirm(name ? `${tr(key)}\n\n${name}` : tr(key));
  }
  const labelIn = (list, id) => { const item = (list || []).find((x) => x.id === id); return item ? item.name || item.label || "" : ""; };
  let modalOpener = null;
  const setAppInert = (on) => { const app = document.getElementById("app"); if (app) app.inert = on; };
  function openModal(html, { sticky = false, style = "" } = {}) {
    const root = document.getElementById("modal-root");
    const redraw = root.hidden === false;
    if (!redraw) modalOpener = document.activeElement;
    const keepId = redraw && document.activeElement ? document.activeElement.id : "";
    root.sticky = sticky; // sticky: a stray click or Escape must not discard what is shown once
    root.innerHTML = `<div class="modal-dialog" role="dialog" aria-modal="true" aria-labelledby="modal-title" tabindex="-1"${style ? ` style="${style}"` : ""}>${html.replace("<h2", '<h2 id="modal-title"')}</div>`;
    root.hidden = false;
    setAppInert(true);
    ((keepId && document.getElementById(keepId)) || root.querySelector?.(".modal-dialog"))?.focus();
  }
  function closeModal() {
    const root = document.getElementById("modal-root");
    root.hidden = true;
    root.innerHTML = "";
    setAppInert(false);
    // A re-render may have replaced the button which opened the dialog.
    const back = modalOpener && (modalOpener.isConnected ? modalOpener : modalOpener.id && document.getElementById(modalOpener.id));
    modalOpener = null;
    back?.focus?.();
  }

  function recoveryCodesModalHtml(codes) {
    const text = codes.join("\n");
    return `<div class="modal-head"><h2>${esc(tr("recoveryTitle"))}</h2></div>
      <div class="modal-body"><p class="muted small">${esc(tr("recoveryHint"))}</p>
        <pre class="mono small" style="white-space:pre-wrap;word-break:break-all;user-select:all;margin:0">${esc(text)}</pre></div>
      <div class="modal-foot" style="flex-wrap:wrap">
        <button class="btn" data-copy-text="${esc(text)}" type="button">${esc(tr("recoveryCopy"))}</button>
        <a class="btn" download="botbook-recovery-codes.txt" href="data:text/plain;charset=utf-8,${encodeURIComponent(`${text}\n`)}">${esc(tr("recoveryDownload"))}</a>
        <button class="btn primary" data-close-modal type="button">${esc(tr("recoverySaved"))}</button>
      </div>`;
  }

  // BACKUP MODELS: an ordered queue of profiles behind the agent's own profile.
  const profileName = (id) => (state.profiles.find((p) => p.id === id) || {}).name || String(id).slice(0, 8);
  const backupLink = (profileId) => ({ profile_id: profileId, mode: "auto", api_key_opt_in: null, hours: null, usage: null });
  // A queue is only a queue behind the current profile; without backups the route stays empty.
  function routeBody(primary, queue, paid, revision) {
    const consent = paid ? true : null;
    const backups = queue.filter((link) => link.profile_id !== primary);
    return {
      links: backups.length ? [backupLink(primary), ...backups].map((link) => ({ ...link, api_key_opt_in: consent })) : [],
      policy: { availability: "always_works", api_key_opt_in: consent },
      selection: "fixed",
      revision
    };
  }

  async function openBackupModal(agentId) {
    const agent = state.agents.find((a) => a.id === agentId);
    if (!agent) return;
    const route = (await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/route`)).data || {};
    state.fallbackEditor = {
      agentId, primary: agent.profileId, revision: route.revision || 0,
      queue: (route.links || []).slice(1),
      models: { ...((state.backupModels || {})[agentId] || {}) },
      adding: null,
      paid: Boolean(route.policy && route.policy.api_key_opt_in)
    };
    openModal(backupModalHtml());
  }

  // Adding a backup asks for the profile first and then for the exact model of that provider.
  function backupAddHtml(free, chosen) {
    const picked = free.find((p) => p.id === chosen) || free[0];
    return `<div class="limit-row">
      <label class="small muted" for="bk-add-profile">${esc(tr("backupProfile"))}</label>
      <select id="bk-add-profile" class="input">${free.map((p) => `<option value="${esc(p.id)}" ${p.id === picked.id ? "selected" : ""}>${esc(p.name)} (${esc(fmtDriverKind(p.kind).label)})</option>`).join("")}</select>
      <label class="small muted" for="bk-add-model-sel">${esc(tr("backupModel"))}</label>
      <div id="bk-add-model-wrap">${renderModelPickerHtml("bk-add", picked.id, "")}</div>
      <button class="btn sm" data-backup-add type="button" style="align-self:flex-start">${svgIcon("plus", 13)} ${esc(tr("backupAdd"))}</button>
    </div>`;
  }
  // Choices on screen are kept before the dialog is drawn again.
  function collectBackupModels(editor) {
    editor.queue.forEach((link, i) => {
      if (document.getElementById(`bk-${i}-model-sel`)) editor.models[link.profile_id] = readModelPickerValue(`bk-${i}`);
    });
  }
  const backupChoices = (editor) => Object.fromEntries(editor.queue.map((link) => [link.profile_id, editor.models[link.profile_id] || ""]).filter(([, model]) => model));

  function backupModalHtml() {
    const editor = state.fallbackEditor;
    const used = new Set([editor.primary, ...editor.queue.map((link) => link.profile_id)]);
    const free = state.profiles.filter((p) => !used.has(p.id));
    const row = (number, name, controls) => `<div class="kv"><span style="display:flex;gap:10px;align-items:center;min-width:0"><b class="num">${number}.</b><span style="overflow-wrap:anywhere">${esc(name)}</span></span><span style="display:flex;gap:4px">${controls}</span></div>`;
    const move = (index, step, label, text, off) => `<button class="btn ghost sm" data-backup-move="${index}:${step}" type="button" aria-label="${esc(label)}" ${off ? "disabled" : ""}>${text}</button>`;
    return `
      <div class="modal-head"><h2>${esc(tr("backupTitle"))} · ${esc(agentName(editor.agentId))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <div class="modal-body">
        <p class="muted small" style="margin:0">${esc(tr("backupHelp"))}</p>
        ${row(1, profileName(editor.primary), `<span class="chip t-info">${esc(tr("backupPrimary"))}</span>`)}
        ${editor.queue.map((link, i) => `<div class="limit-row">${row(i + 2, profileName(link.profile_id),
          move(i, -1, tr("backupUp"), esc(tr("backupUpShort")), i === 0) + move(i, 1, tr("backupDown"), esc(tr("backupDownShort")), i === editor.queue.length - 1)
          + `<button class="btn ghost sm" data-backup-remove="${i}" type="button">${esc(tr("backupRemove"))}</button>`)}
          <label class="small muted" for="bk-${i}-model-sel">${esc(tr("backupModel"))}</label>
          <div>${renderModelPickerHtml(`bk-${i}`, link.profile_id, editor.models[link.profile_id])}</div></div>`).join("")}
        ${editor.queue.length ? "" : `<p class="muted small" style="margin:0">${esc(tr("backupNone"))}</p>`}
        ${free.length ? backupAddHtml(free, editor.adding)
          : editor.queue.length ? "" : `<p class="muted small" style="margin:0">${esc(tr("backupNeedsProfile"))}</p><button class="btn sm" data-open-profile-modal="" type="button" style="align-self:flex-start">${svgIcon("plus", 13)} ${esc(tr("newProfile"))}</button>`}
        <label style="display:flex;gap:8px;align-items:center;font-size:13px"><input type="checkbox" data-backup-paid ${editor.paid ? "checked" : ""}> ${esc(tr("backupPaid"))}</label>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" data-backup-save type="button">${esc(tr("save"))}</button>
        </div>
      </div>`;
  }

  async function handleBackupClick(button) {
    const editor = state.fallbackEditor;
    if (button.hasAttribute("data-agent-backups")) {
      try { await openBackupModal(button.getAttribute("data-agent-backups")); }
      catch (err) { showToast(errText(err), "bad"); }
      return;
    }
    if (!editor) return;
    collectBackupModels(editor);
    if (button.hasAttribute("data-backup-save")) {
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${editor.agentId}/route`, { method: "PUT", body: routeBody(editor.primary, editor.queue, editor.paid, editor.revision) });
        const chosen = backupChoices(editor);
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${editor.agentId}/effort`, { method: "PUT", body: { backup_models: chosen } });
        state.backupModels = { ...(state.backupModels || {}), [editor.agentId]: chosen };
        state.fallbackEditor = null;
        closeModal();
        showToast(tr("backupSaved"), "ok");
      } catch (err) { showToast(errText(err), "bad"); }
      return;
    }
    if (button.hasAttribute("data-backup-add")) {
      const select = document.getElementById("bk-add-profile");
      if (!select || !select.value) return;
      editor.queue.push(backupLink(select.value));
      editor.models[select.value] = readModelPickerValue("bk-add");
      editor.adding = null;
    }
    if (button.hasAttribute("data-backup-remove")) editor.queue.splice(Number(button.getAttribute("data-backup-remove")), 1);
    if (button.hasAttribute("data-backup-move")) {
      const [from, step] = button.getAttribute("data-backup-move").split(":").map(Number);
      const to = from + step;
      if (to >= 0 && to < editor.queue.length) [editor.queue[from], editor.queue[to]] = [editor.queue[to], editor.queue[from]];
    }
    openModal(backupModalHtml());
  }

  // ACCESS AND LIMITS: per agent and account, and per person.
  const BLOCK_TEXT = { not_allowed: "accessNotAllowed", token_limit: "accessTokenLimit", account_percent: "accessAccountPercent", percent_unknown: "accessPercentUnknown" };
  const errorText = (code) => (code === "access_not_allowed" ? tr("errorAccess") : serverText(code));
  const accountRules = (agentId) => ((state.access && state.access.accounts) || []).filter((r) => r.agent_id === agentId);
  const reportsPercent = (profile) => Boolean(profile) && ["claude_cli", "codex_cli"].includes(profile.kind);
  const positive = (value) => (String(value || "").trim() === "" ? null : Math.floor(Number(value)));

  function limitMeter(used, limit, text) {
    const share = limit ? Math.min(100, Math.round((used / limit) * 100)) : 0;
    return `<div style="display:flex;flex-direction:column;gap:3px">
      <span class="small muted">${esc(text)}</span>
      ${limit ? `<span class="meter" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${share}"><span class="${share >= 100 ? "full" : ""}" style="width:${share}%"></span></span>` : ""}
    </div>`;
  }

  function accountRuleHtml(rule, title) {
    const tokens = rule.weekly_tokens ? `${fmtNum(rule.used_tokens)} / ${fmtNum(rule.weekly_tokens)} ${tr("accessTokens")}` : `${fmtNum(rule.used_tokens)} ${tr("accessTokens")} · ${tr("accessNoLimit")}`;
    const percent = rule.max_account_percent
      ? limitMeter(rule.account_percent || 0, rule.max_account_percent, `${tr("accessAccount")}: ${rule.account_percent == null ? "—" : `${rule.account_percent} %`} / ${rule.max_account_percent} %`)
      : "";
    return `<div class="limit-row">
      <div style="display:flex;justify-content:space-between;gap:8px;flex-wrap:wrap;align-items:center"><b style="overflow-wrap:anywhere">${esc(title)}</b><span class="chip ${rule.blocked ? "t-bad" : "t-ok"}">${esc(tr(rule.blocked ? BLOCK_TEXT[rule.blocked] || "accessNotAllowed" : "accessOpen"))}</span></div>
      ${rule.allowed ? limitMeter(rule.used_tokens, rule.weekly_tokens, tokens) + percent : ""}
    </div>`;
  }

  function agentAccessHtml(agentId) {
    if (!state.access) return "";
    const rules = accountRules(agentId);
    return `<div class="card" style="padding:12px 14px;display:flex;flex-direction:column;gap:8px">
      <span class="eyebrow">${esc(tr("accessTitle"))}</span>
      ${rules.length ? rules.map((r) => accountRuleHtml(r, profileName(r.profile_id))).join("") : `<p class="muted small" style="margin:0">${esc(tr("accessNone"))}</p>`}
      <button class="btn sm" data-agent-access="${esc(agentId)}" type="button">${svgIcon("shield", 14)} ${esc(tr("accessEdit"))}</button>
    </div>`;
  }

  function accessOverviewHtml() {
    if (!state.access) return "";
    const limited = state.access.users.filter((u) => u.weekly_tokens || !u.all_agents || !u.all_profiles || u.max_account_percent);
    return `<section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
      <div><h2>${esc(tr("accessOverview"))}</h2><p class="muted small">${esc(tr("accessOverviewHelp"))}</p></div>
      ${state.access.accounts.length || limited.length ? `<div class="model-grid">
        ${state.access.accounts.map((r) => accountRuleHtml(r, `${agentName(r.agent_id)} · ${profileName(r.profile_id)}`)).join("")}
        ${limited.map((u) => `<div class="limit-row"><b>${esc(u.username)}</b><span class="small muted">${esc(u.all_agents ? tr("userAll") : `${tr("userCount")}: ${u.agent_ids.length}`)}${u.all_profiles ? "" : ` · ${esc(tr("userProfileCount"))}: ${u.profile_ids.length}`}${u.max_account_percent ? ` · ${u.max_account_percent} %` : ""}</span>${limitMeter(u.used_tokens, u.weekly_tokens, u.weekly_tokens ? `${fmtNum(u.used_tokens)} / ${fmtNum(u.weekly_tokens)} ${tr("accessTokens")}` : `${fmtNum(u.used_tokens)} ${tr("accessTokens")}`)}</div>`).join("")}
      </div>` : `<p class="muted small">${esc(tr("accessEmpty"))}</p>`}
    </section>`;
  }

  const modalFoot = () => `<div class="modal-foot" style="padding:10px 0 0;border-top:0"><button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button><button class="btn primary" type="submit">${esc(tr("save"))}</button></div>`;
  const numberField = (name, label, value, max, off = false) => `<label class="small" style="display:flex;flex-direction:column;gap:4px;flex:1;min-width:130px">${esc(label)}<input class="input num" name="${name}" type="number" inputmode="numeric" min="1" ${max ? `max="${max}"` : ""} step="1" value="${esc(value ?? "")}" placeholder="${esc(tr("accessNoLimit"))}" ${off ? "disabled" : ""}></label>`;

  function agentAccessModalHtml(agentId) {
    const rules = new Map(accountRules(agentId).map((r) => [r.profile_id, r]));
    return `
      <div class="modal-head"><h2>${esc(tr("accessTitle"))} · ${esc(agentName(agentId))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="agent-access-form" data-agent-id="${esc(agentId)}" class="modal-body">
        <p class="muted small" style="margin:0">${esc(tr("accessHelp"))}</p>
        ${state.profiles.map((p) => {
          const rule = rules.get(p.id);
          return `<fieldset class="limit-row" data-access-profile="${esc(p.id)}">
            <legend style="font-weight:700">${esc(p.name)}</legend>
            <label class="w-toggle"><input type="checkbox" name="allowed" ${!rule || rule.allowed ? "checked" : ""}> ${esc(tr("accessAllowed"))}</label>
            <div style="display:flex;gap:8px;flex-wrap:wrap">${numberField("tokens", tr("accessWeekly"), rule && rule.weekly_tokens)}${numberField("percent", tr("accessPercent"), rule && rule.max_account_percent, 100, !reportsPercent(p))}</div>
            <span class="muted small">${esc(tr(reportsPercent(p) ? "accessPercentNote" : "accessNoPercent"))}</span>
          </fieldset>`;
        }).join("")}
        ${modalFoot()}
      </form>`;
  }

  function userAccessModalHtml(userId) {
    const user = state.access && state.access.users.find((u) => u.user_id === userId);
    if (!user) return "";
    return `
      <div class="modal-head"><h2>${esc(tr("userRights"))} · ${esc(user.username)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="user-access-form" data-user-id="${esc(userId)}" class="modal-body">
        <label class="w-toggle"><input type="checkbox" name="all" ${user.all_agents ? "checked" : ""}> ${esc(tr("userAllAgents"))}</label>
        <fieldset class="limit-row"><legend style="font-weight:700">${esc(tr("userSomeAgents"))}</legend>
          ${state.agents.map((a) => `<label class="w-toggle"><input type="checkbox" name="agent" value="${esc(a.id)}" ${user.agent_ids.includes(a.id) ? "checked" : ""}> ${esc(a.name)}</label>`).join("")}
        </fieldset>
        <label class="w-toggle"><input type="checkbox" name="allprofiles" ${user.all_profiles ? "checked" : ""}> ${esc(tr("userAllProfiles"))}</label>
        <fieldset class="limit-row"><legend style="font-weight:700">${esc(tr("userSomeProfiles"))}</legend>
          ${state.profiles.map((p) => `<label class="w-toggle"><input type="checkbox" name="profile" value="${esc(p.id)}" ${user.profile_ids.includes(p.id) ? "checked" : ""}> ${esc(p.name)}</label>`).join("")}
        </fieldset>
        <div style="display:flex;gap:8px;flex-wrap:wrap">${numberField("tokens", tr("userWeekly"), user.weekly_tokens)}${numberField("percent", tr("userPercent"), user.max_account_percent, 100)}</div>
        <span class="muted small">${esc(tr("userPercentNote"))}</span>
        ${modalFoot()}
      </form>`;
  }

  function accessRulesFrom(rows) {
    return rows.map((row) => ({
      profile_id: row.profile, allowed: row.allowed,
      weekly_tokens: row.allowed ? positive(row.tokens) : null,
      max_account_percent: row.allowed ? positive(row.percent) : null
    }));
  }

  async function submitAccessForm(form) {
    const field = (scope, name) => scope.querySelector(`[name="${name}"]`);
    let path, body, done;
    if (form.id === "agent-access-form") {
      path = `/v1/orgs/${state.orgId}/agents/${form.getAttribute("data-agent-id")}/access-rules`;
      body = { rules: accessRulesFrom([...form.querySelectorAll("[data-access-profile]")].map((row) => ({
        profile: row.getAttribute("data-access-profile"), allowed: field(row, "allowed").checked,
        tokens: field(row, "tokens").value, percent: field(row, "percent").value
      }))) };
      done = tr("accessSaved");
    } else {
      path = `/v1/orgs/${state.orgId}/users/${form.getAttribute("data-user-id")}/access-rule`;
      const all = field(form, "all").checked;
      const allProfiles = field(form, "allprofiles").checked;
      body = { all_agents: all, agent_ids: all ? [] : [...form.querySelectorAll('[name="agent"]:checked')].map((el) => el.value), weekly_tokens: positive(field(form, "tokens").value), all_profiles: allProfiles, profile_ids: allProfiles ? [] : [...form.querySelectorAll('[name="profile"]:checked')].map((el) => el.value), max_account_percent: positive(field(form, "percent").value) };
      done = tr("userSaved");
    }
    try {
      await apiFetch(path, { method: "PUT", body });
      closeModal(); showToast(done, "ok"); await refreshFromApi();
    } catch (err) { showToast(errText(err), "bad"); }
  }

  async function downloadHistory(agentId) {
    try {
      const response = await fetch(`/v1/orgs/${state.orgId}/agents/${agentId}/history`, { headers: { Authorization: `Bearer ${state.token}` } });
      if (!response.ok) throw new Error(String(response.status));
      const link = document.createElement("a");
      link.href = URL.createObjectURL(await response.blob());
      link.download = `${agentName(agentId).replace(/[^\p{L}\p{N}_-]+/gu, "-")}-history.md`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(link.href);
    } catch (_) { showToast(tr("historyFailed"), "bad"); }
  }

  // SETUP BUILDER: a model proposes a plan, a person applies it with their own rights.
  const BUILD_MARK = "[[botbook-builder]]";
  const PLAN_LIMITS = { agents: 20, departments: 10, new_skills: 10, new_vaults: 5, delete_agents: 20, delete_departments: 10 };
  const named = (list, name) => (list || []).find((item) => String(item.name).toLowerCase() === String(name).toLowerCase());
  // Agent JSON can hold anything: only text and numbers are converted (an object's own toString may not be callable).
  const isText = (value) => typeof value === "string";
  const isRecord = (value) => Boolean(value) && typeof value === "object" && !Array.isArray(value);
  const clip = (value, length) => (isText(value) || typeof value === "number" ? String(value) : "").slice(0, length).trim();

  function setupInventory() {
    return {
      profiles: state.profiles.map((p) => ({ name: p.name, kind: p.kind })),
      departments: state.departments.map((d) => d.name),
      agents: state.agents.map((a) => a.name),
      skills: (state.catalogItems || []).map((s) => s.name),
      vaults: ((state.vaultsState && state.vaultsState.vaults) || []).map((v) => v.name)
    };
  }
  function buildMessage(text) {
    return `${text}\n\n${BUILD_MARK}
The person wants you to design this setup. Explain your plan briefly, say plainly if the request is a bad idea, then give exactly one fenced code block tagged botbook-plan containing JSON:
{"departments":[{"name":"","description":""}],"agents":[{"name":"","role":"","profile":"","model":"","effort":"low|medium|high|max","department":"","backups":[""],"skills":[""],"vaults":[""],"first_message":""}],"new_skills":[{"name":"","description":"","content":""}],"new_vaults":[{"name":"","description":"","access":"read_only|read_write"}],"delete_agents":[""],"delete_departments":[""]}
Leave out what is not needed. Use only profile names from the inventory. Names of departments, skills and vaults must exist or be created in the same plan. Delete only when the person asked for it. Nothing happens until the person approves.
Inventory: ${JSON.stringify(setupInventory())}`;
  }
  const withoutBrief = (text) => String(text || "").split(BUILD_MARK)[0].split("[[botbook-design]]")[0].trim();

  // Returns the normalised plan, or the reasons it cannot be used.
  function parsePlan(text) {
    const block = String(text || "").match(/```botbook-plan\s*([\s\S]*?)```/);
    if (!block) return null;
    let raw;
    try { raw = JSON.parse(block[1]); } catch (_) { return { errors: ["JSON"] }; }
    const errors = [];
    const list = (key, valid = isRecord) => {
      const value = raw && raw[key];
      if (value == null) return [];
      if (!Array.isArray(value) || value.length > PLAN_LIMITS[key] || !value.every(valid)) { errors.push(key); return []; }
      return value;
    };
    const names = (value) => (Array.isArray(value) ? value.slice(0, 10).map((v) => clip(v, 80)).filter(Boolean) : []);
    const plan = {
      source: block[1].trim(),
      departments: list("departments").map((d) => ({ name: clip(d.name, 80), description: clip(d.description, 500) })),
      new_skills: list("new_skills").map((s) => ({ name: clip(s.name, 80), description: clip(s.description, 300), content: clip(s.content, 20000) })),
      new_vaults: list("new_vaults").map((v) => ({ name: clip(v.name, 80), description: clip(v.description, 300), access: v.access === "read_write" ? "read_write" : "read_only" })),
      agents: list("agents").map((a) => ({
        name: clip(a.name, 80), role: clip(a.role, 2000), profile: clip(a.profile, 80), model: clip(a.model, 120),
        effort: ["low", "medium", "high", "max"].includes(a.effort) ? a.effort : "medium",
        department: clip(a.department, 80), backups: names(a.backups), skills: names(a.skills), vaults: names(a.vaults),
        first_message: clip(a.first_message, 4000)
      })),
      delete_agents: list("delete_agents", isText).map((n) => clip(n, 80)).filter(Boolean),
      delete_departments: list("delete_departments", isText).map((n) => clip(n, 80)).filter(Boolean)
    };
    const have = setupInventory();
    const known = (existing, added, name) => [...existing, ...added.map((x) => x.name)].some((n) => String(n).toLowerCase() === name.toLowerCase());
    for (const item of [...plan.departments, ...plan.new_skills, ...plan.new_vaults, ...plan.agents]) if (!item.name) errors.push("name");
    for (const a of plan.agents) {
      if (known(have.agents, [], a.name)) errors.push(`${a.name}: ${tr("planNewAgent")}?`);
      for (const p of [a.profile, ...a.backups]) if (!named(state.profiles, p)) errors.push(`${a.name}: profile "${p}"`);
      if (a.model && !/^[A-Za-z0-9_.:\/-]+$/.test(a.model)) errors.push(`${a.name}: model`);
      if (a.department && !known(have.departments, plan.departments, a.department)) errors.push(`${a.name}: ${a.department}`);
      for (const s of a.skills) if (!known(have.skills, plan.new_skills, s)) errors.push(`${a.name}: ${s}`);
      for (const v of a.vaults) if (!known(have.vaults, plan.new_vaults, v)) errors.push(`${a.name}: ${v}`);
    }
    for (const n of plan.delete_agents) if (!named(state.agents, n)) errors.push(`${tr("planRemoveAgent")}: ${n}?`);
    for (const n of plan.delete_departments) if (!named(state.departments, n)) errors.push(`${tr("planRemoveDept")}: ${n}?`);
    return errors.length ? { errors: [...new Set(errors)].slice(0, 12) } : plan;
  }
  const removals = (plan) => plan.delete_agents.length + plan.delete_departments.length;
  const planSize = (plan) => plan.departments.length + plan.new_skills.length + plan.new_vaults.length + plan.agents.length + removals(plan);

  // Whatever a plan will write can be read before applying it: long texts fold, they are never cut.
  function foldedText(label, text, open = false) {
    return `<details class="fold"${open ? " open" : ""}><summary>${esc(tr(label))} (${text.length})</summary><pre>${esc(text)}</pre></details>`;
  }

  function planLines(plan, open = false) {
    const line = (kind, name, detail = "", texts = "") => `<li><b>${esc(tr(kind))}:</b> ${esc(name)}${detail ? `<span class="muted small"> · ${esc(detail)}</span>` : ""}${texts}</li>`;
    const text = (label, value) => (value ? foldedText(label, value, open) : "");
    return [
      ...plan.departments.map((d) => line("planNewDept", d.name, d.description)),
      ...plan.new_vaults.map((v) => line("planNewVault", v.name, [v.access, v.description].filter(Boolean).join(" · "))),
      ...plan.new_skills.map((s) => line("planNewSkill", s.name, s.description, text("planContent", s.content || s.description || s.name))),
      ...plan.agents.map((a) => line("planNewAgent", a.name, [a.profile, a.model, a.effort, a.department, a.backups.length ? `${tr("planBackups")}: ${a.backups.join(" → ")}` : "", a.skills.join(", "), a.vaults.join(", ")].filter(Boolean).join(" · "), text("planRole", a.role) + text("planFirst", a.first_message))),
      ...plan.delete_agents.map((n) => line("planRemoveAgent", n)),
      ...plan.delete_departments.map((n) => line("planRemoveDept", n))
    ].join("");
  }

  // DESIGN: an agent describes an animated scene as short JSON; only this renderer turns it into a file.
  // Nothing the agent writes is executed: every value is checked, text is escaped and there is no script.
  const DESIGN_MARK = "[[botbook-design]]";
  const DESIGN_BLOCK = /```botbook-design\s*([\s\S]*?)```/;
  const DESIGN_EASE = { linear: "linear", in: "cubic-bezier(.55,0,1,.45)", out: "cubic-bezier(.16,1,.3,1)", inout: "cubic-bezier(.65,0,.35,1)" };
  const DESIGN_FONT = { sans: "'Avenir Next', 'Segoe UI', sans-serif", serif: "Georgia, 'Times New Roman', serif", mono: "ui-monospace, Menlo, monospace" };
  function designMessage(text) {
    return `${text}\n\n${DESIGN_MARK}
Answer with a short sentence and exactly one fenced code block tagged botbook-design containing an animated scene as JSON (no HTML, CSS or JavaScript):
{"title":"","width":960,"height":540,"background":"#101820","duration":6,"loop":true,"layers":[
{"type":"box","x":480,"y":270,"w":300,"h":120,"radius":12,"fill":"#e8552d","stroke":"#000000","strokeWidth":0,"keys":[{"t":0,"y":330,"opacity":0},{"t":0.8,"y":270,"opacity":1,"ease":"out"}]},
{"type":"ellipse","x":0,"y":0,"w":80,"h":80,"fill":"#ffffff"},
{"type":"text","x":480,"y":270,"text":"","size":48,"weight":700,"font":"sans|serif|mono","align":"middle|start|end","fill":"#ffffff"},
{"type":"path","x":0,"y":0,"d":"M0 0 L40 0","fill":"none","stroke":"#ffffff","strokeWidth":4}]}
A layer may have "place" with manual offsets per screen: {"all":{"dx":0,"dy":0,"scale":1},"desktop":{},"tablet":{},"phone":{}}; keep the ones you are given. The scene is fitted into every screen, centred; keep important content inside it.
x and y are the centre of a box or ellipse, the anchor of a text and the origin of a path. keys are optional; each has t in seconds and any of x, y, scale, rotate (degrees), opacity, ease (linear|in|out|inout, how this key is reached). Colours are #rgb, #rrggbb, #rrggbbaa or none. Later layers are on top; at most 80 layers and 20 keys per layer. Design with one clear idea, a small palette, readable contrast and calm motion. When asked for a change, return the whole scene again.`;
  }

  // Returns the checked scene, or the reasons it cannot be shown.
  function parseDesign(text) {
    const block = String(text || "").match(DESIGN_BLOCK);
    if (!block) return null;
    let raw;
    try { raw = JSON.parse(block[1]); } catch (_) { return { errors: ["JSON"] }; }
    if (!raw || !Array.isArray(raw.layers) || !raw.layers.length || raw.layers.length > 80) return { errors: ["layers (1–80)"] };
    const num = (v, fallback, min, max) => (typeof v === "number" && Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : fallback);
    const colour = (v, fallback) => (isText(v) && /^(none|#[0-9a-fA-F]{3}|#[0-9a-fA-F]{6}|#[0-9a-fA-F]{8})$/.test(v) ? v : fallback);
    const duration = num(raw.duration, 6, 0.5, 60);
    const errors = [];
    const layers = raw.layers.map((l, i) => {
      if (!l || !["box", "ellipse", "text", "path"].includes(l.type)) { errors.push(`layers[${i}].type`); return null; }
      if (l.type === "path" && !(isText(l.d) && /^[Mm][MmLlHhVvCcSsQqTtAaZz0-9eE .,+-]{1,4000}$/.test(l.d))) { errors.push(`layers[${i}].d`); return null; }
      const base = { x: num(l.x, 0, -8000, 8000), y: num(l.y, 0, -8000, 8000), scale: num(l.scale, 1, 0, 50), rotate: num(l.rotate, 0, -3600, 3600), opacity: num(l.opacity, 1, 0, 1) };
      let last = base;
      const keys = (Array.isArray(l.keys) ? l.keys.slice(0, 20) : [])
        .map((k) => ({ ...k, t: num(k && k.t, 0, 0, duration) }))
        .sort((a, b) => a.t - b.t)
        .map((k) => {
          last = { x: num(k.x, last.x, -8000, 8000), y: num(k.y, last.y, -8000, 8000), scale: num(k.scale, last.scale, 0, 50), rotate: num(k.rotate, last.rotate, -3600, 3600), opacity: num(k.opacity, last.opacity, 0, 1) };
          return { ...last, t: k.t, ease: k && isText(k.ease) && Object.hasOwn(DESIGN_EASE, k.ease) ? k.ease : "inout" };
        });
      return {
        type: l.type, base, keys, d: l.d,
        w: num(l.w, 100, 0, 8000), h: num(l.h, 100, 0, 8000), radius: num(l.radius, 0, 0, 4000),
        fill: colour(l.fill, "#888888"), stroke: colour(l.stroke, "none"), strokeWidth: num(l.strokeWidth, 0, 0, 200),
        text: clip(l.text, 400), size: num(l.size, 32, 4, 600), weight: num(l.weight, 500, 100, 900),
        font: isText(l.font) && Object.hasOwn(DESIGN_FONT, l.font) ? l.font : "sans", align: ["start", "middle", "end"].includes(l.align) ? l.align : "middle",
        place: checkPlace(l.place)
      };
    });
    if (errors.length) return { errors: errors.slice(0, 12) };
    return { title: clip(raw.title, 80) || "design", width: num(raw.width, 960, 64, 4000), height: num(raw.height, 540, 64, 4000), background: colour(raw.background, "#ffffff"), duration, loop: raw.loop !== false, layers, raw };
  }

  // Screens the scene is shown on. `kind` picks which manual offsets apply; "scene" is the scene itself.
  const DESIGN_SCREENS = [
    { id: "scene", kind: "all" },
    { id: "desktop", kind: "desktop", w: 1440, h: 900 }, { id: "laptop", kind: "desktop", w: 1280, h: 800 },
    { id: "tabletWide", kind: "tablet", w: 1024, h: 768 }, { id: "tablet", kind: "tablet", w: 768, h: 1024 },
    { id: "phone", kind: "phone", w: 390, h: 844 }, { id: "phoneSmall", kind: "phone", w: 360, h: 640 }
  ];
  const DESIGN_KINDS = ["all", "desktop", "tablet", "phone"];
  function checkPlace(raw) {
    const place = {};
    for (const kind of DESIGN_KINDS) {
      const p = raw && raw[kind];
      if (!p || typeof p !== "object") continue;
      const n = (v, fallback, min, max) => (typeof v === "number" && Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : fallback);
      place[kind] = { dx: n(p.dx, 0, -8000, 8000), dy: n(p.dy, 0, -8000, 8000), scale: n(p.scale, 1, 0.1, 10) };
    }
    return place;
  }
  // Offsets for every screen plus those of this kind of screen.
  function placeFor(layer, kind) {
    const all = layer.place.all || { dx: 0, dy: 0, scale: 1 };
    const own = (kind !== "all" && layer.place[kind]) || { dx: 0, dy: 0, scale: 1 };
    return { dx: all.dx + own.dx, dy: all.dy + own.dy, scale: all.scale * own.scale };
  }
  const screenOf = (scene, id) => {
    const found = DESIGN_SCREENS.find((s) => s.id === id) || DESIGN_SCREENS[0];
    return found.w ? found : { ...found, w: scene.width, h: scene.height };
  };
  // The part of the scene's coordinates a screen shows: the whole scene, centred.
  function screenBox(scene, screen) {
    const a = screen.w / screen.h;
    const w = a > scene.width / scene.height ? scene.height * a : scene.width;
    const h = w / a;
    return [(scene.width - w) / 2, (scene.height - h) / 2, w, h].map((v) => +v.toFixed(2));
  }

  // Style and shapes. With `kind` the offsets of that screen apply; without it the file picks them by width.
  function designParts(scene, kind) {
    const pose = (p) => `transform:translate(${p.x}px,${p.y}px) rotate(${p.rotate}deg) scale(${p.scale});opacity:${p.opacity}`;
    const css = [];
    const placed = (k) => scene.layers.map((l, i) => { const p = placeFor(l, k); return `.bbd-p${i}{transform:translate(${p.dx}px,${p.dy}px)}.bbd-s${i}{transform:scale(${p.scale})}`; }).join("");
    if (kind) css.push(placed(kind));
    else css.push(placed("all"), `@media (max-width:600px){${placed("phone")}}@media (min-width:601px) and (max-width:1100px){${placed("tablet")}}@media (min-width:1101px){${placed("desktop")}}`);
    const body = scene.layers.map((l, i) => {
      if (l.keys.length) {
        const frames = [...l.keys];
        if (frames[0].t > 0) frames.unshift({ ...l.base, t: 0 });
        if (frames[frames.length - 1].t < scene.duration) frames.push({ ...frames[frames.length - 1], t: scene.duration });
        // CSS applies a frame's timing to the segment which starts there, so it comes from the next key.
        css.push(`@keyframes bbd-k${i}{${frames.map((f, n) => `${+(f.t / scene.duration * 100).toFixed(3)}%{${pose(f)}${frames[n + 1] && frames[n + 1].ease ? `;animation-timing-function:${DESIGN_EASE[frames[n + 1].ease]}` : ""}}`).join("")}}`);
        css.push(`.bbd-l${i}{animation:bbd-k${i} ${scene.duration}s ${scene.loop ? "infinite" : "1"} both}`);
      }
      const paint = `fill="${l.fill}" stroke="${l.stroke}" stroke-width="${l.strokeWidth}"`;
      const shape = l.type === "box" ? `<rect x="${-l.w / 2}" y="${-l.h / 2}" width="${l.w}" height="${l.h}" rx="${l.radius}" ${paint}/>`
        : l.type === "ellipse" ? `<ellipse rx="${l.w / 2}" ry="${l.h / 2}" ${paint}/>`
        : l.type === "path" ? `<path d="${l.d}" stroke-linecap="round" stroke-linejoin="round" ${paint}/>`
        : `<text text-anchor="${l.align}" dominant-baseline="middle" font-family="${esc(DESIGN_FONT[l.font])}" font-size="${l.size}" font-weight="${l.weight}" ${paint}>${l.text.split("\n").map((line, n, all) => `<tspan x="0" dy="${n ? l.size * 1.2 : -(all.length - 1) * l.size * 0.6}">${esc(line)}</tspan>`).join("")}</text>`;
      return `<g class="bbd-p${i}" data-layer="${i}"><g class="bbd-l${i}" style="${pose(l.base)}"><g class="bbd-s${i}">${shape}</g></g></g>`;
    }).join("");
    return { css: css.join(""), body };
  }

  // A standalone HTML file. `at` freezes it at that second.
  function designDocument(scene, at = null) {
    const { css, body } = designParts(scene);
    const still = (t) => `g{animation-play-state:paused!important;animation-delay:-${+t.toFixed(3)}s!important}`;
    const end = Math.max(0, scene.duration - 0.001);
    const freeze = at === null ? `@media (prefers-reduced-motion:reduce){${still(end)}}` : still(Math.min(end, Math.max(0, at)));
    return `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(scene.title)}</title><style>html,body{margin:0;height:100%;overflow:hidden;background:${scene.background === "none" ? "transparent" : scene.background}}svg{display:block;width:100%;height:100%;overflow:visible}${css}${freeze}</style></head><body><svg viewBox="0 0 ${scene.width} ${scene.height}" role="img" aria-label="${esc(scene.title)}">${body}</svg></body></html>`;
  }

  // The preview lives in the page so it can be dragged and measured; it holds only checked values.
  function designStageSvg(scene, screenId) {
    const screen = screenOf(scene, screenId);
    const { css, body } = designParts(scene, screen.kind);
    return `<svg id="design-stage" class="design-stage" tabindex="0" viewBox="${screenBox(scene, screen).join(" ")}" role="img" aria-label="${esc(scene.title)}" style="aspect-ratio:${screen.w}/${screen.h};width:min(100%, calc(56vh * ${+(screen.w / screen.h).toFixed(4)}));background:${scene.background === "none" ? "transparent" : scene.background}"><style>${css}</style>${body}</svg>`;
  }

  // Finds trouble in measured frames. Boxes are in the screen's own pixels.
  function designProblems(samples, screen, loop) {
    const found = new Map();
    const add = (kind, layer, t, other) => { const key = `${kind}:${layer}:${other ?? ""}`; if (!found.has(key)) found.set(key, { kind, layer, other, t: +t.toFixed(2), screen: screen.id }); };
    const diagonal = Math.hypot(screen.w, screen.h);
    const seen = (b) => b && b.painted && b.opacity > 0.15 && b.w * b.h > 0;
    const outside = (b) => b.x < -2 || b.y < -2 || b.x + b.w > screen.w + 2 || b.y + b.h > screen.h + 2;
    const backdrop = (b) => b.w * b.h > screen.w * screen.h * 0.9;
    const centre = (b) => [b.x + b.w / 2, b.y + b.h / 2];
    const apart = (a, b) => Math.hypot(centre(a)[0] - centre(b)[0], centre(a)[1] - centre(b)[1]);
    const shared = (a, b) => Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
    const textOut = new Map();
    samples.forEach((frame, n) => {
      const last = n === samples.length - 1;
      frame.boxes.forEach((b, i) => {
        if (!seen(b)) return;
        // Entering from outside is fine; staying cut off is not.
        if (!backdrop(b) && outside(b)) {
          if (last) add("off", i, frame.t);
          if (b.type === "text") { textOut.set(i, (textOut.get(i) || 0) + 1); if (textOut.get(i) > samples.length * 0.4) add("off", i, frame.t); }
        }
        const before = n && samples[n - 1].boxes[i];
        if (before && seen(before) && apart(before, b) / Math.max(0.001, frame.t - samples[n - 1].t) > diagonal * 4.5) add("jump", i, frame.t);
        if (b.type === "text" && b.fontPx < 11) add("small", i, frame.t);
      });
    });
    // Covered text is judged at a few settled moments, so things passing by briefly are not all reported.
    for (const part of [0.4, 0.7, 1]) {
      const frame = samples[Math.min(samples.length - 1, Math.floor(part * (samples.length - 1)))];
      if (!frame) continue;
      frame.boxes.forEach((text, i) => {
        if (!seen(text) || text.type !== "text") return;
        frame.boxes.forEach((over, j) => {
          if (j === i || !seen(over) || over.opacity < 0.5 || (j < i && over.type !== "text") || (over.type === "text" && j < i)) return;
          if (shared(text, over) > text.w * text.h * 0.08) add("covered", i, frame.t, j);
        });
      });
    }
    if (loop && samples.length > 1) {
      samples[samples.length - 1].boxes.forEach((end, i) => {
        const begin = samples[0].boxes[i];
        if (seen(end) && seen(begin) && apart(begin, end) > diagonal * 0.05) add("seam", i, samples[samples.length - 1].t);
      });
    }
    return [...found.values()].slice(0, 40);
  }

  // Steps the animation on the stage and measures every layer. Needs a real browser.
  // Scenes come from agents, so it gives the tab a turn now and then; null means the stage was replaced meanwhile.
  async function measureStage(stage, scene, screen) {
    const animations = stage.getAnimations({ subtree: true });
    animations.forEach((a) => a.pause());
    const end = scene.duration * 1000 - 1;
    const steps = Math.min(600, Math.ceil(scene.duration * 30));
    const samples = [];
    let since = Date.now();
    for (let n = 0; n <= steps; n += 1) {
      if (Date.now() - since > 40) {
        await new Promise((resume) => setTimeout(resume, 0));
        if (!stage.isConnected) return null;
        since = Date.now();
      }
      const ms = (end * n) / steps;
      animations.forEach((a) => { a.currentTime = ms; });
      const frame = stage.getBoundingClientRect();
      const unit = screen.w / (frame.width || 1);
      const perScene = screen.w / screenBox(scene, screen)[2];
      samples.push({ t: ms / 1000, boxes: scene.layers.map((l, i) => {
        const outer = stage.querySelector(`[data-layer="${i}"]`);
        const moving = outer.firstElementChild;
        const rect = outer.getBoundingClientRect();
        const style = getComputedStyle(moving);
        const scale = Math.abs(new DOMMatrixReadOnly(style.transform === "none" ? undefined : style.transform).a) || 1;
        return { type: l.type, x: (rect.left - frame.left) * unit, y: (rect.top - frame.top) * unit, w: rect.width * unit, h: rect.height * unit,
          opacity: Number(style.opacity), painted: l.fill !== "none" || (l.stroke !== "none" && l.strokeWidth > 0), fontPx: l.type === "text" ? l.size * scale * placeFor(l, screen.kind).scale * perScene : 0 };
      }) });
    }
    return samples;
  }

  // State of the open preview. Manual edits are kept per answer in this browser.
  const designKey = (taskId) => `botbook.design.${state.orgId || "local"}.${taskId}`;
  function savedPlaces(taskId, scene) {
    try {
      const saved = JSON.parse(localStorage.getItem(designKey(taskId)) || "null");
      if (Array.isArray(saved)) scene.layers.forEach((l, i) => { if (saved[i]) l.place = checkPlace(saved[i]); });
    } catch (_) {}
    return scene;
  }
  const keepPlaces = (view) => { try { localStorage.setItem(designKey(view.taskId), JSON.stringify(view.scene.layers.map((l) => l.place))); } catch (_) {} };
  function nudgeLayer(view, index, dx, dy, factor = 1) {
    const layer = view.scene.layers[index];
    if (!layer) return;
    const kind = screenOf(view.scene, view.screen).kind;
    const p = layer.place[kind] || { dx: 0, dy: 0, scale: 1 };
    layer.place[kind] = checkPlace({ [kind]: { dx: +(p.dx + dx).toFixed(1), dy: +(p.dy + dy).toFixed(1), scale: +(p.scale * factor).toFixed(3) } })[kind];
  }
  const layerName = (scene, i) => { const l = scene.layers[i]; return `#${i + 1} ${l.type}${l.text ? ` “${l.text.slice(0, 24)}”` : ""}`; };
  const problemLine = (scene, p) => (p.kind === "fps" ? `${tr("issueFps")}: ${p.value} FPS (${screenList(p)})`
    : `${screenList(p)} · ${p.t} s · ${layerName(scene, p.layer)}: ${tr(`issue_${p.kind}`)}${p.other == null ? "" : ` ${layerName(scene, p.other)}`}`);
  // The same fault on several screens is one line which names them.
  function groupProblems(problems) {
    const groups = new Map();
    for (const p of problems) {
      const key = `${p.kind}:${p.layer}:${p.other ?? ""}`;
      if (!groups.has(key)) groups.set(key, { ...p, screens: [] });
      groups.get(key).screens.push(p.screen);
    }
    return [...groups.values()];
  }
  const screenList = (p) => (p.screens && p.screens.length === DESIGN_SCREENS.length ? tr("allScreens") : (p.screens || [p.screen]).map(screenLabel).join(", "));
  const screenLabel = (id) => { const s = DESIGN_SCREENS.find((x) => x.id === id) || DESIGN_SCREENS[0]; return s.w ? `${tr(`screen_${s.id}`)} ${s.w}×${s.h}` : tr("screen_scene"); };
  function errorPacket(view) {
    const scene = view.scene;
    const raw = { ...scene.raw, layers: scene.raw.layers.map((l, i) => ({ ...l, place: scene.layers[i].place })) };
    const lines = groupProblems(view.problems).map((p) => `- ${problemLine(scene, p)}`);
    return `${tr("packetAsk")}\n${lines.join("\n") || `- ${tr("packetNone")}`}\n\n\`\`\`json\n${JSON.stringify(raw)}\n\`\`\``;
  }

  const designView = () => state.design;
  function problemsHtml(view) {
    if (!view.problems.length) return `<p class="small" style="margin:0;color:var(--ok-ink)">${esc(tr("checkClean"))}</p>`;
    const groups = groupProblems(view.problems);
    return `<b class="small">${esc(tr("checkFound"))}: ${groups.length}</b><ul class="plan-list design-issues">${groups.map((p, n) => `<li><button type="button" class="design-issue" data-design-issue="${n}">${esc(problemLine(view.scene, p))}</button></li>`).join("")}</ul>`;
  }
  // Shows every screen once on the stage, measures it, then restores the chosen one.
  async function checkDesign() {
    const view = designView();
    const box = document.getElementById("design-box");
    if (!view || !box) return;
    const problems = view.problems.filter((p) => p.kind === "fps");
    for (const screen of DESIGN_SCREENS) {
      box.innerHTML = designStageSvg(view.scene, screen.id);
      const stage = document.getElementById("design-stage");
      // A stage which is not on screen measures as empty and must not read as "no problems".
      if (!stage || !stage.getAnimations || !stage.getBoundingClientRect().width) return;
      const full = screenOf(view.scene, screen.id);
      const samples = await measureStage(stage, view.scene, full);
      if (!samples || designView() !== view) return;
      problems.push(...designProblems(samples, full, view.scene.loop));
    }
    view.problems = problems;
    document.getElementById("design-problems").innerHTML = problemsHtml(view);
    showStage(0, true);
  }
  function showStage(seconds, play) {
    const view = designView();
    const box = document.getElementById("design-box");
    if (!view || !box) return;
    box.innerHTML = designStageSvg(view.scene, view.screen);
    const stage = document.getElementById("design-stage");
    if (!stage || !stage.getAnimations) return;
    stage.getAnimations({ subtree: true }).forEach((a) => { a.currentTime = seconds * 1000; if (play) a.play(); else a.pause(); });
    const picked = stage.querySelector(`[data-layer="${view.layer}"]`);
    if (picked) picked.classList.add("design-picked");
    view.playing = play;
    view.time = seconds;
  }
  // Frames the browser really draws while the scene plays; a slow average becomes a problem in the packet.
  function watchFps() {
    const view = designView();
    let since = performance.now(), last = since, frames = 0, worst = 0, windows = 0;
    const tick = (now) => {
      const label = document.getElementById("design-fps");
      if (!label || state.design !== view) return;
      frames += 1; worst = Math.max(worst, now - last); last = now;
      if (now - since >= 1000) {
        const fps = Math.round((frames * 1000) / (now - since));
        label.textContent = `${fps} FPS · ${Math.round(worst)} ms`;
        windows += 1;
        // The first window includes the check itself, and a hidden tab draws no frames.
        if (windows > 1 && view.playing && !document.hidden && fps < 50 && !view.problems.some((p) => p.kind === "fps")) {
          view.problems.push({ kind: "fps", value: fps, screen: view.screen });
          document.getElementById("design-problems").innerHTML = problemsHtml(view);
        }
        since = now; frames = 0; worst = 0;
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }
  function openDesign(taskId) {
    const scene = designOf(taskId);
    if (!scene) return;
    state.design = { taskId, scene, screen: "scene", layer: 0, problems: [], playing: true, time: 0, drag: null };
    openModal(designModalHtml(taskId, scene));
    showStage(0, true);
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(() => { checkDesign().then(watchFps); });
  }
  function designDragStart(e) {
    const view = designView();
    const target = e.target && e.target.closest && e.target.closest("#design-stage [data-layer]");
    if (!view || !target) return;
    e.preventDefault();
    const stage = document.getElementById("design-stage");
    view.layer = Number(target.getAttribute("data-layer"));
    document.getElementById("design-layer").value = String(view.layer);
    stage.querySelectorAll(".design-picked").forEach((g) => g.classList.remove("design-picked"));
    target.classList.add("design-picked");
    stage.getAnimations({ subtree: true }).forEach((a) => a.pause());
    view.playing = false;
    const first = stage.getAnimations({ subtree: true })[0];
    if (first) view.time = (Number(first.currentTime) / 1000) % view.scene.duration;
    view.drag = { x: e.clientX, y: e.clientY, unit: stage.viewBox.baseVal.width / stage.getBoundingClientRect().width, from: placeFor(view.scene.layers[view.layer], screenOf(view.scene, view.screen).kind), dx: 0, dy: 0, node: target };
    if (stage.setPointerCapture && e.pointerId != null) stage.setPointerCapture(e.pointerId);
  }
  function designDragMove(e) {
    const view = designView();
    if (!view || !view.drag) return;
    const d = view.drag;
    d.dx = (e.clientX - d.x) * d.unit; d.dy = (e.clientY - d.y) * d.unit;
    d.node.style.transform = `translate(${d.from.dx + d.dx}px,${d.from.dy + d.dy}px)`;
  }
  function designDragEnd() {
    const view = designView();
    if (!view || !view.drag) return;
    const d = view.drag;
    view.drag = null;
    if (!d.dx && !d.dy) return;
    d.node.style.transform = "";
    editDesign(d.dx, d.dy);
  }
  function editDesign(dx, dy, factor = 1) {
    const view = designView();
    nudgeLayer(view, view.layer, dx, dy, factor);
    keepPlaces(view);
    showStage(view.time, false);
    document.getElementById("design-time").value = String(view.time);
    document.getElementById("design-clock").textContent = `${view.time.toFixed(2)} s`;
  }
  function designArrows(e) {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!state.design || !step || !e.target || e.target.id !== "design-stage") return;
    e.preventDefault();
    const size = e.shiftKey ? 10 : 1;
    editDesign(step[0] * size, step[1] * size);
    document.getElementById("design-stage").focus();
  }

  const askedFor = (message, mark) => (state.chatMessages || []).some((m) => m.role === "user" && m.taskId === message.taskId && String(m.text).includes(mark));
  function designCardHtml(message) {
    const scene = parseDesign(message.text);
    if (!scene) return "";
    if (scene.errors) return `<div class="plan-card" role="alert"><b>${esc(tr("designInvalid"))}</b><span class="small">${esc(scene.errors.join("; "))}</span></div>`;
    return `<div class="plan-card"><b>${esc(scene.title)}</b><span class="muted small">${scene.width}×${scene.height} · ${scene.duration} s · ${scene.layers.length} ${esc(tr("designLayers"))}</span>
      <button class="btn primary sm" data-design-open="${esc(message.taskId)}" type="button">${esc(tr("designShow"))}</button></div>`;
  }
  function designModalHtml(taskId, scene) {
    const button = (attr, label, primary) => `<button class="btn sm ${primary ? "primary" : ""}" ${attr} type="button">${esc(tr(label))}</button>`;
    return `<div class="modal-head"><h2>${esc(scene.title)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <div class="modal-body design-body">
        <div class="design-row" role="group" aria-label="${esc(tr("designScreen"))}">${DESIGN_SCREENS.map((s) => `<button class="mode-btn" type="button" data-design-screen="${s.id}" aria-pressed="${s.id === "scene"}">${esc(screenLabel(s.id))}</button>`).join("")}</div>
        <div id="design-box">${designStageSvg(scene, "scene")}</div>
        <div class="design-row">${button("data-design-play", "designPlay")}
          <input id="design-time" type="range" data-design-time min="0" max="${scene.duration}" step="0.05" value="0" aria-label="${esc(tr("designTime"))}" style="flex:1 1 160px;min-width:0">
          <output id="design-clock" class="num small">0.00 s</output><output id="design-fps" class="num small chip">… FPS</output></div>
        <p class="muted small" style="margin:0">${esc(tr("designEditHint"))}</p>
        <div class="design-row"><select id="design-layer" class="input" data-design-layer aria-label="${esc(tr("designLayer"))}" style="flex:1 1 180px;min-width:0">${scene.layers.map((l, i) => `<option value="${i}">${esc(layerName(scene, i))}</option>`).join("")}</select>
          ${button('data-design-size="0.9"', "designSmaller")}${button('data-design-size="1.1"', "designBigger")}${button("data-design-reset", "designReset")}</div>
        <div id="design-problems" aria-live="polite"><p class="muted small" style="margin:0">${esc(tr("checkRunning"))}</p></div>
        <div class="design-row">${button("data-design-check", "designCheck")}${button("data-design-send", "designSend", true)}${button("data-design-save", "designSave")}</div>
      </div>`;
  }
  const designOf = (taskId) => {
    const message = (state.chatMessages || []).find((m) => m.role !== "user" && m.taskId === taskId);
    const scene = message && parseDesign(message.text);
    return scene && !scene.errors ? savedPlaces(taskId, scene) : null;
  };
  function designClick(e) {
    const open = e.target.closest("[data-design-open]");
    if (open) { openDesign(open.getAttribute("data-design-open")); return true; }
    const view = designView();
    const hit = e.target.closest("[data-design-screen], [data-design-play], [data-design-size], [data-design-reset], [data-design-check], [data-design-send], [data-design-save], [data-design-issue]");
    if (!view || !hit) return false;
    const has = (name) => hit.getAttribute(name) !== null;
    if (has("data-design-screen")) {
      view.screen = hit.getAttribute("data-design-screen");
      document.querySelectorAll("[data-design-screen]").forEach((b) => b.setAttribute("aria-pressed", String(b === hit)));
      showStage(0, true);
    } else if (has("data-design-play")) showStage(0, true);
    else if (has("data-design-size")) editDesign(0, 0, Number(hit.getAttribute("data-design-size")));
    else if (has("data-design-reset")) {
      delete view.scene.layers[view.layer].place[screenOf(view.scene, view.screen).kind];
      editDesign(0, 0);
    } else if (has("data-design-check")) { view.problems = []; checkDesign(); }
    else if (has("data-design-issue")) {
      const p = groupProblems(view.problems)[Number(hit.getAttribute("data-design-issue"))];
      if (!p) return true;
      view.screen = p.screen;
      if (p.layer != null) { view.layer = p.layer; document.getElementById("design-layer").value = String(p.layer); }
      document.querySelectorAll("[data-design-screen]").forEach((b) => b.setAttribute("aria-pressed", String(b.getAttribute("data-design-screen") === p.screen)));
      document.getElementById("design-time").value = String(p.t || 0);
      document.getElementById("design-clock").textContent = `${Number(p.t || 0).toFixed(2)} s`;
      showStage(p.t || 0, false);
    } else if (has("data-design-send")) {
      // The packet goes into the message box, so the person reads it before it is sent.
      state.designMode = true; state.buildMode = false; state.continueSession = state.activeSessionId;
      const draft = state.chatDrafts[chatDraftKey()] || "", packet = errorPacket(view);
      state.chatDrafts[chatDraftKey()] = draft.includes(packet) ? draft : [draft, packet].filter(Boolean).join("\n\n");
      state.design = null;
      closeModal(); render();
    } else {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([designDocument(view.scene)], { type: "text/html" }));
      link.download = `${projectSlug(view.scene.title) || "design"}.html`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(link.href);
    }
    return true;
  }

  const appliedKey = () => `botbook.appliedPlans.${state.orgId || "local"}`;
  const appliedPlans = () => { try { return JSON.parse(localStorage.getItem(appliedKey()) || "[]"); } catch (_) { return []; } };
  // Only the server's mark on an administrator's builder request makes an answer actionable: message
  // text, which a channel sender controls, never does. Others see a preview without Apply.
  function planCardHtml(message) {
    const admin = Boolean(state.actor && (state.actor.role === "owner" || state.actor.role === "admin"));
    const asked = (state.chatMessages || []).some((m) => m.role === "user" && m.taskId === message.taskId && (admin ? m.setupBuilder === true : String(m.text).includes(BUILD_MARK)));
    if (!asked) return "";
    // An applied plan no longer validates, because what it created now exists.
    if (appliedPlans().includes(message.taskId)) return `<div class="plan-card"><span class="chip t-ok">${esc(tr("planApplied"))}</span></div>`;
    const plan = parsePlan(message.text);
    if (!plan) return "";
    if (plan.errors) return `<div class="plan-card" role="alert"><b>${esc(tr("planInvalid"))}</b><span class="small">${esc(plan.errors.join("; "))}</span></div>`;
    if (!planSize(plan)) return `<div class="plan-card"><span class="muted small">${esc(tr("planEmpty"))}</span></div>`;
    return `<div class="plan-card"><span class="eyebrow">${esc(tr("planTitle"))}</span><ul>${planLines(plan)}</ul>
      ${foldedText("planRaw", plan.source)}
      ${admin ? `<button class="btn primary sm" data-plan-apply="${esc(message.taskId)}" type="button">${esc(tr("planApply"))}</button>` : `<span class="muted small">${esc(tr("planAdminOnly"))}</span>`}</div>`;
  }

  function planModalHtml(taskId, plan) {
    const many = removals(plan) > 3;
    return `<div class="modal-head"><h2>${esc(tr("planTitle"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="plan-form" data-task-id="${esc(taskId)}" class="modal-body">
        <ul class="plan-list">${planLines(plan, true)}</ul>
        ${plan.source ? foldedText("planRaw", plan.source) : ""}
        ${removals(plan) ? `<p role="alert" style="margin:0;color:var(--bad-ink);font-weight:600">${esc(tr("planDeletes"))}: ${removals(plan)}</p>` : ""}
        ${many ? `<label class="small" style="display:flex;flex-direction:column;gap:4px">${esc(tr("planTypeWord"))} ${esc(tr("planWord"))}<input class="input" name="word" autocomplete="off" required pattern="${esc(tr("planWord"))}"></label>` : ""}
        <div id="plan-progress" aria-live="polite"></div>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0"><button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button><button class="btn primary" type="submit">${esc(tr("planConfirm"))}</button></div>
      </form>`;
  }

  // Applies a plan step by step with the person's own session; the server checks every step.
  async function applyPlan(plan, report) {
    const o = `/v1/orgs/${state.orgId}`;
    const call = async (path, options) => (await apiFetch(path, options)).data;
    const key = () => `ui-plan-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    const step = async (label, work) => {
      try { await work(); report(label, true); } catch (err) { report(`${label}: ${errText(err)}`, false); }
    };
    for (const d of plan.departments) await step(`${tr("planNewDept")} ${d.name}`, () => call(`${o}/departments`, { method: "POST", headers: { "Idempotency-Key": key() }, body: { name: d.name, description: d.description } }));
    for (const v of plan.new_vaults) await step(`${tr("planNewVault")} ${v.name}`, () => call(`${o}/vaults`, { method: "POST", body: { name: v.name, path: null, description: v.description, access_mode: v.access } }));
    for (const s of plan.new_skills) await step(`${tr("planNewSkill")} ${s.name}`, () => call(`${o}/catalog`, { method: "POST", body: { kind: "skill", name: s.name, description: s.description, content: s.content || s.description || s.name, created_by: state.userName || "admin" } }));
    for (const a of plan.agents) {
      await step(`${tr("planNewAgent")} ${a.name}`, async () => {
        const profile = named(state.profiles, a.profile);
        const agent = await call(`${o}/agents`, { method: "POST", body: { name: a.name, profile_id: profile.id } });
        if (a.role) await call(`${o}/agents/${agent.id}/description`, { method: "PUT", body: { description: a.role, expected_revision: 0 } });
        await call(`${o}/agents/${agent.id}/effort`, { method: "PUT", body: { effort: a.effort, model: a.model || "" } });
        if (a.backups.length) {
          const route = await call(`${o}/agents/${agent.id}/route`);
          await call(`${o}/agents/${agent.id}/route`, { method: "PUT", body: routeBody(profile.id, a.backups.map((n) => backupLink(named(state.profiles, n).id)), false, (route && route.revision) || 0) });
        }
        if (a.department) {
          const dept = named(await call(`${o}/departments`), a.department);
          await call(`${o}/departments/${dept.id}/members`, { method: "PUT", body: { agents: [...new Set([...(dept.members || dept.agents || []), agent.id])], expected_revision: dept.revision || 0 } });
        }
        if (a.vaults.length) {
          const all = ((await call(`${o}/vaults`)) || {}).vaults || [];
          for (const n of a.vaults) { const v = named(all, n); await call(`${o}/vaults/${v.id}`, { method: "PUT", body: { assigned_agent_ids: [...new Set([...(v.assigned_agent_ids || []), agent.id])] } }); }
        }
        if (a.skills.length) {
          const all = await call(`${o}/catalog`);
          for (const n of a.skills) { const s = named(all, n); await call(`${o}/catalog/${s.id}`, { method: "PUT", body: { assigned_agent_ids: [...new Set([...(s.assigned_agent_ids || []), agent.id])] } }); }
        }
        if (a.first_message) {
          const session = await call(`${o}/sessions`, { method: "POST", body: { title: sessionTitle(a.first_message), agent_id: agent.id, shared: false } });
          await call(`${o}/sessions/${session.id}/messages`, { method: "POST", headers: { "Idempotency-Key": key() }, body: { content: a.first_message, approval: false, deferrable: false } });
        }
      });
    }
    for (const n of plan.delete_agents) await step(`${tr("planRemoveAgent")} ${n}`, () => { const agent = named(state.agents, n); return call(`${o}/agents/${agent.id}/remove`, { method: "POST", body: { confirm_name: agent.name } }); });
    for (const n of plan.delete_departments) await step(`${tr("planRemoveDept")} ${n}`, async () => {
      const dept = named(await call(`${o}/departments`), n);
      await call(`${o}/departments/${dept.id}`, { method: "DELETE", body: { expected_revision: dept.revision || 0 } });
    });
  }

  async function submitPlan(form) {
    const taskId = form.getAttribute("data-task-id");
    const message = (state.chatMessages || []).find((m) => m.role !== "user" && m.taskId === taskId);
    const plan = message && parsePlan(message.text);
    if (!plan || plan.errors) return;
    const word = form.querySelector('[name="word"]');
    if (removals(plan) > 3 && (!word || word.value !== tr("planWord"))) return;
    const button = form.querySelector('button[type="submit"]');
    button.disabled = true;
    button.textContent = tr("planRunning");
    // Marked first: a plan which failed halfway must not run twice.
    try { localStorage.setItem(appliedKey(), JSON.stringify([...appliedPlans(), taskId].slice(-200))); } catch (_) {}
    const progress = form.querySelector("#plan-progress");
    await applyPlan(plan, (label, ok) => progress.insertAdjacentHTML("beforeend", `<div class="small" style="color:var(${ok ? "--ok-ink" : "--bad-ink"})">${esc(label)}: ${esc(tr(ok ? "planDone" : "planFailed"))}</div>`));
    button.remove();
    await refreshFromApi();
  }

  function removeAgentModalHtml(agentId) {
    const name = agentName(agentId);
    return `<div class="modal-head"><h2>${esc(tr("removeAgent"))} · ${esc(name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="remove-agent-form" data-agent-id="${esc(agentId)}" class="modal-body">
        <p style="margin:0">${esc(tr("removeAgentHelp"))}</p>
        <input class="input" name="confirm" autocomplete="off" required aria-label="${esc(name)}" placeholder="${esc(name)}">
        <div class="modal-foot" style="padding:10px 0 0;border-top:0"><button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button><button class="btn primary" type="submit">${esc(tr("removeAgent"))}</button></div>
      </form>`;
  }

  // CODE: a script for a desktop terminal which clones the repository and starts Claude Code with a
  // coordinator and its team. The server stores nothing and no credential leaves Botbook.
  const CODE_MODELS = [["claude-sonnet-5-5", "Sonnet 5.5"], ["claude-opus-5-5", "Opus 5.5"], ["claude-haiku-5-5", "Haiku 5.5"], ["claude-fable-5-2", "Fable 5.2"]];
  const CODE_EFFORTS = ["low", "medium", "high", "xhigh", "max"];
  const modelLabel = (id) => (CODE_MODELS.find((m) => m[0] === id) || [id, id])[1];
  // The unfinished coding form holds a prompt, so it is kept per user.
  const codingKey = () => `botbook.coding.${state.orgId || "local"}.${String(state.userName || "").toLowerCase()}`;
  // A form saved per organization by an older version moves to whoever opens it first.
  function adoptCodingForm(key) {
    const old = `botbook.coding.${state.orgId || "local"}`;
    try {
      const value = localStorage.getItem(old);
      if (value === null) return;
      if (localStorage.getItem(key) === null) localStorage.setItem(key, value);
      localStorage.removeItem(old);
    } catch (_) {}
  }
  function coding() {
    if (state.codingKey !== codingKey()) {
      state.codingKey = codingKey();
      adoptCodingForm(state.codingKey);
      let saved = null;
      try { saved = JSON.parse(localStorage.getItem(state.codingKey) || "null"); } catch (_) {}
      state.coding = { name: "", repo: "", prompt: "", profile: "", ownBranches: false, autoPush: true, lead: { model: "claude-opus-5-5", effort: "high" }, team: [], draft: { count: 1, model: "claude-sonnet-5-5", custom: "", effort: "medium", role: "" }, ...(saved || {}) };
      state.codingScript = null;
    }
    return state.coding;
  }
  const saveCoding = () => { try { localStorage.setItem(codingKey(), JSON.stringify(state.coding)); } catch (_) {} };
  const validModel = (m) => /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/.test(String(m));
  // Only plain https and ssh forms; nothing a shell or git could read as an option or a secret.
  const validRepo = (url) => /^https:\/\/[A-Za-z0-9.-]+(:\d+)?\/[A-Za-z0-9._~\/-]+$/.test(url) || /^git@[A-Za-z0-9.-]+:[A-Za-z0-9._\/-]+$/.test(url);
  const projectSlug = (name) => String(name).normalize("NFKD").toLowerCase().replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40);

  // A named profile gets its own Claude Code sign-in folder in the desktop, so accounts never mix.
  const codeProfileDir = (project) => {
    const prof = state.profiles.find((p) => p.id === project.profile && p.kind === "claude_cli");
    // Keyed by profile id: names that slug alike (or non-Latin names) must not share a sign-in folder.
    const key = prof ? String(prof.id).replace(/[^A-Za-z0-9_-]/g, "_") : "";
    return key ? `export CLAUDE_CONFIG_DIR="$HOME/.botbook-profiles/${key}"; mkdir -p "$CLAUDE_CONFIG_DIR"` : "";
  };

  function teamAgents(team, slug, ownBranches, autoPush) {
    const agents = {};
    const seen = {};
    for (const group of team) {
      const short = (modelLabel(group.model).split(/[ .]/)[0] || "worker").toLowerCase().replace(/[^a-z0-9-]/g, "") || "worker";
      for (let i = 0; i < group.count; i += 1) {
        seen[short] = (seen[short] || 0) + 1;
        const role = group.role || "General software work given by the coordinator.";
        const name = `${short}-${seen[short]}`;
        const place = ownBranches ? ` Work only inside the folder ../work/${name}, a git worktree on your own branch botbook/${slug}/${name}; run git there with git -C ../work/${name} and commit after every finished step.` : "";
        const push = autoPush ? " Checkpoints are committed and pushed to GitHub automatically; never force push, never push another branch, and stop if GitHub does not work." : " Never push.";
        agents[name] = {
          description: `${modelLabel(group.model)} worker, ${group.effort} effort. ${role}`,
          prompt: `You are a worker in a coding team. Your role: ${role} Work only on the subtask you are given, say what you changed and what you could not verify.${place}${push}`,
          model: group.model, effort: group.effort
        };
      }
    }
    return agents;
  }

  // Commits and pushes every project branch. A failed push marks GitHub as down, and the hooks then stop Claude.
  function saveScript(slug) {
    return `#!/usr/bin/env bash
# Usage: save.sh [--if-due|--check]
base="$HOME/botbook-projects/${slug}"
down="$base/GITHUB_DOWN"
stop() {
  printf '{"continue":false,"stopReason":"GitHub does not work, so the work stopped. Details: ~/botbook-projects/${slug}/GITHUB_DOWN","hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"GitHub does not work"}}\\n'
  exit 0
}
if [ "\${1:-}" = "--check" ]; then
  [ -f "$down" ] && stop
  exit 0
fi
if [ "\${1:-}" = "--if-due" ] && [ -n "$(find "$base/.last-save" -mmin -5 2>/dev/null)" ]; then exit 0; fi
# A lock left by a killed hook expires after 10 minutes.
mkdir "$base/.save-lock" 2>/dev/null || { [ -n "$(find "$base/.save-lock" -maxdepth 0 -mmin +10 2>/dev/null)" ] && rm -rf "$base/.save-lock" && mkdir "$base/.save-lock" 2>/dev/null || exit 0; }
trap 'rmdir "$base/.save-lock"' EXIT
export GIT_TERMINAL_PROMPT=0
while IFS= read -r dir; do
  branch=$(git -C "$dir" symbolic-ref --quiet --short HEAD) || continue
  case "$branch" in botbook/${slug}/*) ;; *) continue ;; esac
  gitdir=$(git -C "$dir" rev-parse --absolute-git-dir) || continue
  # Never auto-commit a half finished merge: that would commit conflict markers.
  if [ ! -e "$gitdir/MERGE_HEAD" ] && [ ! -e "$gitdir/CHERRY_PICK_HEAD" ] && [ ! -d "$gitdir/rebase-merge" ] && [ ! -d "$gitdir/rebase-apply" ]; then
    git -C "$dir" add -A >/dev/null 2>&1
    git -C "$dir" reset -q -- ':(glob)**/.env' ':(glob)**/.env.*' ':(glob)**/*.pem' ':(glob)**/*.key' ':(glob)**/id_rsa*' ':(glob)**/id_ed25519*' ':(glob)**/.credentials.json' >/dev/null 2>&1
    git -C "$dir" diff --cached --quiet || git -C "$dir" commit -q -m "wip(botbook): checkpoint $branch" >/dev/null 2>&1
  fi
  sent=""
  for try in 1 2 3; do
    if out=$(git -C "$dir" push -q -u origin "$branch" 2>&1); then sent=1; break; fi
    [ "$try" = 3 ] || sleep "\${BOTBOOK_RETRY_WAIT:-10}"
  done
  if [ -z "$sent" ]; then printf '%s\\n%s\\n' "push of $branch failed" "$out" > "$down"; stop; fi
done < <(git -C "$base/repo" worktree list --porcelain | sed -n 's/^worktree //p')
rm -f "$down"
touch "$base/.last-save"`;
  }

  const saveHooks = (slug) => {
    const run = (arg) => [{ hooks: [{ type: "command", command: `bash "$HOME/botbook-projects/${slug}/save.sh"${arg}`, timeout: 300 }] }];
    return { hooks: { PreToolUse: run(" --check"), PostToolUse: run(" --if-due"), SubagentStop: run(""), Stop: run("") } };
  };

  // Run inside repo/: the project branch, one worktree per worker, and a push check before Claude starts.
  function branchLines(slug, agents, ownBranches, autoPush) {
    if (!ownBranches && !autoPush) return [];
    const lines = [
      'git config user.email >/dev/null || git config user.email "botbook@localhost"',
      'git config user.name >/dev/null || git config user.name "Botbook agent"',
      autoPush
        ? 'GIT_TERMINAL_PROMPT=0 git fetch -q origin || { echo "GitHub does not work or you are not signed in (try: gh auth login). Stopping."; exit 1; }'
        : "git fetch -q origin || true",
      `lead="botbook/${slug}/lead"`,
      'if git show-ref -q --verify "refs/heads/$lead"; then git switch -q "$lead"; elif git show-ref -q --verify "refs/remotes/origin/$lead"; then git switch -q -c "$lead" "origin/$lead"; else git switch -q -c "$lead"; fi'
    ];
    if (ownBranches && Object.keys(agents).length) lines.push(
      'mkdir -p "$base/work"',
      `for worker in ${Object.keys(agents).join(" ")}; do
  branch="botbook/${slug}/$worker"
  [ -e "$base/work/$worker/.git" ] && continue
  if git show-ref -q --verify "refs/heads/$branch"; then git worktree add -q "$base/work/$worker" "$branch"
  elif git show-ref -q --verify "refs/remotes/origin/$branch"; then git worktree add -q -b "$branch" "$base/work/$worker" "origin/$branch"
  else git worktree add -q -b "$branch" "$base/work/$worker" HEAD
  fi
done`
    );
    if (autoPush) lines.push(
      'rm -f "$base/GITHUB_DOWN" "$base/.last-save"',
      'rmdir "$base/.save-lock" 2>/dev/null || true',
      'bash "$base/save.sh"',
      '[ ! -f "$base/GITHUB_DOWN" ] || { cat "$base/GITHUB_DOWN"; echo "GitHub does not work or you may not push. Stopping."; exit 1; }'
    );
    return lines;
  }

  // A quoted heredoc expands nothing; the end marker must not appear as a line of the text.
  function heredoc(file, tag, text) {
    let marker = tag;
    const lines = String(text).split("\n");
    while (lines.includes(marker)) marker += "_X";
    return `cat > ${file} <<'${marker}'\n${lines.join("\n")}\n${marker}`;
  }

  function codingScript(project, mode = "new") {
    const slug = projectSlug(project.name);
    const repo = String(project.repo).trim();
    const prompt = String(project.prompt).replace(/\r/g, "").trim();
    const total = project.team.reduce((sum, g) => sum + g.count, 0);
    if (!slug) return { error: "codeBadName" };
    if (!validRepo(repo)) return { error: "codeBadRepo" };
    if (!prompt && mode === "new") return { error: "codeBadPrompt" };
    if (total > 20) return { error: "codeTooMany" };
    if (![project.lead, ...project.team].every((g) => validModel(g.model) && CODE_EFFORTS.includes(g.effort))) return { error: "codeBadModel" };
    const ownBranches = Boolean(project.ownBranches);
    const autoPush = project.autoPush !== false;
    const agents = teamAgents(project.team, slug, ownBranches, autoPush);
    const roster = Object.entries(agents).map(([name, a]) => `- ${name}: ${a.description}`).join("\n") || "- no workers; you do the work yourself";
    const brief = `You coordinate a coding team on the project "${project.name.replace(/"/g, "'")}" in this git repository.

Your workers:
${roster}

Before changing anything:
1. Read the repository enough to judge the task.
2. Say plainly if the plan below is weak or risky, and whether this team is a poor fit. Propose a better plan and a better team (count, model, effort) with reasons.
3. Wait for my approval.

After approval: ${ownBranches || autoPush ? `you are on the branch botbook/${slug}/lead` : "create a new branch"}, split the work, give independent subtasks to workers in parallel, review what they return, run the project's checks, and commit. If the project has a user interface, check it at 390×844, 768×1024 and 1440×900 before you call it done: frame rate, layout shifts, jumping elements, overlaps and anything leaving the screen. List what you find as an error report, fix it and check again; say what you could not check.${ownBranches ? " Each worker has its own folder ../work/<name> and branch; merge their reviewed branches into yours." : ""} ${autoPush ? `Commit small finished steps often. Every botbook/${slug}/ branch is committed and pushed to GitHub automatically. Never push any other branch, never force push or rewrite history. If GitHub does not work, stop and tell me.` : "Never push or rewrite history unless I ask."}

The task:
${prompt}`;
    const setup = [
      ...(autoPush ? [heredoc("save.sh", "BOTBOOK_SAVE", saveScript(slug)), heredoc("settings.json", "BOTBOOK_SETTINGS", JSON.stringify(saveHooks(slug)))] : [])
    ];
    const extra = `${autoPush ? " --settings ../settings.json" : ""}${ownBranches && total ? ' --add-dir "$base/work"' : ""}`;
    // `--continue` reopens the latest conversation of the directory, `--resume` lists them.
    const again = mode === "new" ? null : [
      "#!/usr/bin/env bash",
      "set -euo pipefail",
      'command -v claude >/dev/null || { echo "Install Claude Code first (https://code.claude.com/docs), then run this script again."; exit 1; }',
      `base="$HOME/botbook-projects/${slug}"`,
      `[ -d "$base/repo/.git" ] || { echo "Run the project once with the new-run script first."; exit 1; }`,
      'cd "$base"',
      heredoc("agents.json", "BOTBOOK_AGENTS", JSON.stringify(agents)),
      ...setup,
      ...(codeProfileDir(project) ? [codeProfileDir(project)] : []),
      "cd repo",
      ...branchLines(slug, agents, ownBranches, autoPush),
      `exec claude ${mode === "resume" ? "--resume" : "--continue"} --model '${project.lead.model}' --effort '${project.lead.effort}'${extra} --agents "$(cat ../agents.json)"`
    ].join("\n");
    const script = again || [
      "#!/usr/bin/env bash",
      "set -euo pipefail",
      `# Botbook coding project: ${slug}`,
      'command -v git >/dev/null || { echo "git is missing: sudo apt-get update && sudo apt-get install -y git"; exit 1; }',
      'command -v claude >/dev/null || { echo "Install Claude Code first (https://code.claude.com/docs), then run this script again."; exit 1; }',
      `base="$HOME/botbook-projects/${slug}"`,
      'mkdir -p "$base"',
      'cd "$base"',
      `[ -d repo/.git ] || git clone -- '${repo}' repo`,
      heredoc("agents.json", "BOTBOOK_AGENTS", JSON.stringify(agents)),
      heredoc("brief.md", "BOTBOOK_BRIEF", brief),
      ...setup,
      ...(codeProfileDir(project) ? [codeProfileDir(project)] : []),
      "cd repo",
      ...branchLines(slug, agents, ownBranches, autoPush),
      `exec claude --model '${project.lead.model}' --effort '${project.lead.effort}'${extra} --permission-mode plan --agents "$(cat ../agents.json)" "$(cat ../brief.md)"`
    ].join("\n");
    const file = `/tmp/botbook-${slug}${mode === "new" ? "" : `-${mode}`}.sh`;
    // Pasted into an interactive terminal, so it runs as its own bash and leaves the shell alone.
    // `set +H` keeps a pasted "!" from being read as shell history.
    return { slug, mode, script: `set +H 2>/dev/null || true\n${heredoc(file, "BOTBOOK_SCRIPT", script)}\nbash ${file}`, agents: total };
  }

  const projectsKey = () => `botbook.codingProjects.${state.orgId || "local"}`;
  function codingProjects() {
    try { const list = JSON.parse(localStorage.getItem(projectsKey()) || "[]"); return Array.isArray(list) ? list : []; } catch (_) { return []; }
  }
  // A project is remembered under its folder name once a script was made for it.
  function rememberProject() {
    const c = coding();
    const slug = projectSlug(c.name);
    const saved = { slug, owner: (state.actor && state.actor.user_id) || "", name: c.name, repo: c.repo, prompt: c.prompt, profile: c.profile || "", ownBranches: Boolean(c.ownBranches), autoPush: c.autoPush !== false, lead: c.lead, team: c.team, updated: Date.now() };
    try { localStorage.setItem(projectsKey(), JSON.stringify([saved, ...codingProjects().filter((p) => p.slug !== slug)].slice(0, 50))); } catch (_) {}
  }
  function openProject(slug) {
    const found = codingProjects().find((p) => p.slug === slug);
    if (!found) return false;
    const c = coding();
    Object.assign(c, { name: found.name, repo: found.repo, prompt: found.prompt, profile: found.profile || "", ownBranches: Boolean(found.ownBranches), autoPush: found.autoPush !== false, lead: { ...found.lead }, team: found.team.map((g) => ({ ...g })) });
    state.codingScript = null;
    saveCoding();
    return true;
  }
  function forgetProject(slug) {
    try { localStorage.setItem(projectsKey(), JSON.stringify(codingProjects().filter((p) => p.slug !== slug))); } catch (_) {}
  }
  function newProject() {
    Object.assign(coding(), { name: "", repo: "", prompt: "", team: [], ownBranches: false, autoPush: true });
    state.codingScript = null;
    saveCoding();
  }
  function projectListHtml() {
    const projects = codingProjects();
    if (!projects.length) return "";
    const current = projectSlug(coding().name);
    const me = (state.actor && state.actor.user_id) || "";
    // Projects saved before owners were recorded count as the signed-in person's own.
    const mine = (p) => !p.owner || p.owner === me;
    const shown = state.codeAll ? projects : projects.filter(mine);
    const tab = (all, label) => `<button class="btn sm ${Boolean(state.codeAll) === all ? "primary" : ""}" data-code-scope="${all ? "all" : "mine"}" type="button">${esc(tr(label))}</button>`;
    const action = (slug, name, label, primary) => `<button class="btn sm ${primary ? "primary" : ""}" data-code-project="${name}" data-slug="${esc(slug)}" type="button">${esc(tr(label))}</button>`;
    return `<section class="card section-card">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap"><h2>${esc(tr("codeProjects"))}</h2><button class="btn sm" data-code-project="new" type="button">${svgIcon("plus", 14)} ${esc(tr("codeNewProject"))}</button></div>
      <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">${tab(false, "codeMine")}${tab(true, "codeAll")}<input class="input" id="code-search" data-code-search type="search" maxlength="80" placeholder="${esc(tr("codeSearch"))}" aria-label="${esc(tr("codeSearch"))}" style="flex:1 1 180px;min-width:0"></div>
      ${shown.length ? "" : `<p class="muted small" style="margin:0">${esc(tr("codeNoMatch"))}</p>`}
      ${shown.map((p) => `<div class="code-project ${p.slug === current ? "sel" : ""}" data-search="${esc(`${p.name} ${p.repo}`.toLowerCase())}">
        <div style="min-width:0;flex:1 1 220px"><b style="overflow-wrap:anywhere">${esc(p.name)}</b>${mine(p) ? "" : ` <span class="chip">${esc(tr("codeOthers"))}</span>`}
          <div class="muted small" style="overflow-wrap:anywhere">${esc(p.repo)}</div>
          <div class="muted small">${esc(p.team.map((g) => `${g.count}× ${modelLabel(g.model)}`).join(", ") || modelLabel(p.lead.model))}</div></div>
        <div style="display:flex;gap:6px;flex-wrap:wrap">${action(p.slug, "continue", "codeResume", true)}${action(p.slug, "resume", "codePick")}${action(p.slug, "open", "codeOpen")}${action(p.slug, "forget", "codeForget")}</div>
      </div>`).join("")}
    </section>`;
  }

  const modelSelect = (name, value, withCustom) => `<select class="input" data-coding="${name}" aria-label="${esc(tr("codeModel"))}">${CODE_MODELS.map(([id, label]) => `<option value="${id}" ${value === id ? "selected" : ""}>Claude ${label}</option>`).join("")}${withCustom ? `<option value="" ${value === "" ? "selected" : ""}>${esc(tr("codeCustom"))}</option>` : ""}</select>`;
  const profileSelect = (value) => `<select class="input" data-coding="profile" aria-label="${esc(tr("codeProfile"))}"><option value="">${esc(tr("codeProfileDefault"))}</option>${state.profiles.filter((p) => p.kind === "claude_cli").map((p) => `<option value="${esc(p.id)}" ${value === p.id ? "selected" : ""}>${esc(p.name)}</option>`).join("")}</select>`;
  const effortSelect = (name, value) => `<select class="input" data-coding="${name}" aria-label="${esc(tr("codeEffort"))}">${CODE_EFFORTS.map((e) => `<option value="${e}" ${value === e ? "selected" : ""}>${e}</option>`).join("")}</select>`;
  const field = (label, control, grow = 1) => `<label class="small" style="display:flex;flex-direction:column;gap:4px;flex:${grow} 1 160px;min-width:0">${esc(label)}${control}</label>`;

  const codeToggle = (name, on, label, hint) => `<label class="small" style="display:flex;gap:8px;align-items:flex-start"><input type="checkbox" data-coding="${name}" ${on ? "checked" : ""}><span><b>${esc(tr(label))}</b><br><span class="muted">${esc(tr(hint))}</span></span></label>`;

  function viewCoding() {
    const c = coding();
    const desktops = ((state.desktopContainers && state.desktopContainers.containers) || []).filter((d) => d.state === "running" && d.url);
    const result = state.codingScript;
    return `<div class="page"><div class="page-inner">
      <div><h1>${esc(tr("codeTitle"))}</h1><p class="muted">${esc(tr("codeSub"))}</p></div>
      ${projectListHtml()}
      <section id="code-form" class="card section-card">
        <div style="display:flex;gap:10px;flex-wrap:wrap">
          ${field(tr("codeName"), `<input id="code-name" class="input" data-coding="name" maxlength="80" value="${esc(c.name)}">`)}
          ${field(tr("codeRepo"), `<input id="code-repo" class="input mono" data-coding="repo" maxlength="300" placeholder="${esc(tr("codeRepoHint"))}" value="${esc(c.repo)}">`, 2)}
        </div>
        ${field(tr("codePrompt"), `<textarea id="code-prompt" class="input" data-coding="prompt" rows="5" maxlength="12000">${esc(c.prompt)}</textarea>`)}
        ${codeToggle("ownBranches", Boolean(c.ownBranches), "codeOwnBranches", "codeOwnBranchesHint")}
        ${codeToggle("autoPush", c.autoPush !== false, "codeAutoPush", "codeAutoPushHint")}
      </section>
      <section class="card section-card">
        <div><h2>${esc(tr("codeLead"))}</h2><p class="muted small">${esc(tr("codeLeadHint"))} ${esc(tr("codeProfileHint"))}</p></div>
        <div style="display:flex;gap:10px;flex-wrap:wrap">${field(tr("codeProfile"), profileSelect(c.profile))}${field(tr("codeModel"), modelSelect("lead.model", c.lead.model))}${field(tr("codeEffort"), effortSelect("lead.effort", c.lead.effort))}</div>
      </section>
      <section class="card section-card">
        <h2>${esc(tr("codeTeam"))}</h2>
        ${c.team.length ? c.team.map((g, i) => `<div class="kv"><span style="min-width:0;overflow-wrap:anywhere"><b>${g.count}× ${esc(modelLabel(g.model))}</b> <span class="muted">· ${esc(g.effort)}${g.role ? ` · ${esc(g.role)}` : ""}</span></span><button class="btn ghost sm" data-code-remove="${i}" type="button">${esc(tr("codeRemove"))}</button></div>`).join("") : `<p class="muted small" style="margin:0">${esc(tr("codeNoTeam"))}</p>`}
        <div style="display:flex;gap:10px;flex-wrap:wrap;align-items:flex-end;padding-top:10px;border-top:1px solid var(--border-soft)">
          ${field(tr("codeCount"), `<input id="code-count" class="input num" data-coding="draft.count" type="number" inputmode="numeric" min="1" max="8" value="${esc(c.draft.count)}">`, 0)}
          ${field(tr("codeModel"), modelSelect("draft.model", c.draft.model, true))}
          ${c.draft.model === "" ? field(tr("codeCustom"), `<input id="code-custom" class="input mono" data-coding="draft.custom" maxlength="80" value="${esc(c.draft.custom)}">`) : ""}
          ${field(tr("codeEffort"), effortSelect("draft.effort", c.draft.effort))}
          ${field(tr("codeRole"), `<input id="code-role" class="input" data-coding="draft.role" maxlength="200" value="${esc(c.draft.role)}">`, 2)}
          <button class="btn" data-code-add type="button">${svgIcon("plus", 15)} ${esc(tr("codeAdd"))}</button>
        </div>
      </section>
      <div><button class="btn primary" data-code-make type="button">${esc(tr("codeMake"))}</button></div>
      ${result ? result.error ? `<p role="alert" style="color:var(--bad-ink);font-weight:600">${esc(tr(result.error))}</p>` : `<section class="card section-card">
        <div><h2>${esc(tr("codeScript"))}</h2><p class="muted small">${esc(tr(result.mode === "new" ? "codeSteps" : "codeContinueSteps"))}</p></div>
        <pre class="code-script" tabindex="0">${esc(result.script)}</pre>
        <div style="display:flex;gap:8px;flex-wrap:wrap">
          <button class="btn primary sm" data-copy-text="${esc(result.script)}" type="button">${esc(tr("codeCopy"))}</button>
          <button class="btn sm" data-code-download type="button">${esc(tr("codeDownload"))}</button>
          ${desktops.map((d) => `<a class="btn sm" href="${esc(d.url.replace("://0.0.0.0:", `://${window.location.hostname}:`))}" target="_blank" rel="noopener noreferrer" style="text-decoration:none">${esc(tr("codeOpenDesk"))}${desktops.length > 1 ? ` …${esc(d.name.slice(-4))}` : ""}</a>`).join("")}
        </div>
        ${desktops.length ? "" : `<p class="muted small" style="margin:0">${esc(tr("codeNoDesk"))}</p>`}
      </section>` : ""}
    </div></div>`;
  }

  function showScript() {
    const box = document.querySelector(".code-script");
    if (box && box.scrollIntoView) box.scrollIntoView({ block: "nearest" });
  }

  function setCodingField(path, value) {
    const c = coding();
    const [head, tail] = path.split(".");
    if (tail) c[head][tail] = tail === "count" ? Math.min(8, Math.max(1, Math.floor(Number(value)) || 1)) : value;
    else c[head] = value;
    state.codingScript = null;
    saveCoding();
  }

  function addTeamGroup() {
    const c = coding();
    const model = c.draft.model || c.draft.custom.trim();
    if (!validModel(model)) { state.codingScript = { error: "codeBadModel" }; return false; }
    if (c.team.reduce((sum, g) => sum + g.count, 0) + c.draft.count > 20) { state.codingScript = { error: "codeTooMany" }; return false; }
    c.team.push({ count: c.draft.count, model, effort: c.draft.effort, role: c.draft.role.trim() });
    state.codingScript = null;
    saveCoding();
    return true;
  }

  function openMoreSheet() {
    openModal(`
      <div class="modal-head"><h2>${esc(tr("more"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <div class="modal-body">
        <button class="btn" data-nav="coding" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("bolt", 18)} ${esc(tr("codeNav"))}</button>
        <button class="btn" data-nav="chat" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("chat", 18)} ${esc(tr("chat"))}</button>
        <button class="btn" data-nav="overview" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("home", 18)} ${esc(tr("overview"))}</button>
        <button class="btn" data-nav="tasks" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("tasks", 18)} ${esc(tr("tasks"))}</button>
        <button class="btn" data-nav="vaults" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("book", 18)} ${esc(tr("ovVaults"))}</button>
        <button class="btn" data-nav="usage" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("bars", 18)} ${esc(tr("usage"))}</button>
        <button class="btn" data-nav="rooms" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("rooms", 18)} ${esc(tr("rooms"))}</button>
        <button class="btn" data-nav="integrations" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("link", 18)} ${esc(tr("integrations"))}</button>
        <button class="btn" data-nav="security" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("shield", 18)} ${esc(tr("security"))}</button>
      </div>
    `);
  }

  function openProfileModal(presetId) {
    const preset = state.presets.find((p) => p.id === presetId);
    openModal(`
      <div class="modal-head"><h2>${esc(tr("newProfile"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="profile-form" class="modal-body">
        <div><label class="eyebrow" for="pf-name">${esc(tr("profileName"))}</label><input id="pf-name" class="input" required value="${esc(preset ? preset.display_name : "")}" placeholder="${esc(tr("ovProfileHint"))}"></div>
        <div>
          <label class="eyebrow" for="pf-kind">${esc(tr("driverKind"))}</label>
          <select id="pf-kind" class="input">
            <option value="openai_endpoint" selected>${esc(tr("lxEndpointOpt"))}</option>
            <option value="claude_cli">claude_cli (Claude Code: Sonnet 4.6 / Opus 4.6 / Haiku 4.5)</option>
            <option value="codex_cli">codex_cli (OpenAI Codex: GPT-5.3 Codex / GPT-5.2)</option>
            <option value="antigravity_cli">antigravity_cli (Google Antigravity: Gemini 2.5 Pro/Flash)</option>
          </select>
        </div>
        <div id="pf-endpoint-fields">
          <div style="margin-bottom:10px"><label class="eyebrow" for="pf-origin">${esc(tr("endpointOrigin"))}</label><input id="pf-origin" class="input mono" value="${esc(preset ? preset.default_origin : "http://127.0.0.1:11434")}"></div>
          <div><label class="eyebrow" for="pf-model">${esc(tr("modelName"))}</label><input id="pf-model" class="input mono" value="${esc(preset ? (preset.ollama_tag || preset.model) : "qwen3-coder:30b")}"></div>
        </div>
        <label id="pf-consent-wrap" class="small" style="display:none;gap:8px;align-items:flex-start"><input id="pf-consent" type="checkbox"><span>${esc(tr("claudeConsent"))}</span></label>
        <div id="pf-cli-note" class="agent-desc-text" style="display:none">
          ${tr("mdProfileNote")}
        </div>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>
    `);
  }

  function openEndpointEditModal(profileId) {
    const p = state.profiles.find((x) => x.id === profileId);
    if (!p) return;
    openModal(`
      <div class="modal-head"><h2>${esc(tr("ixEditEndpoint"))} · ${esc(p.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="endpoint-edit-form" data-profile-id="${esc(p.id)}" data-rev="${esc(p.endpointRev || 0)}" class="modal-body">
        <div><label class="eyebrow" for="ep-origin">${esc(tr("endpointOrigin"))}</label><input id="ep-origin" class="input mono" required value="${esc(p.origin)}"></div>
        <div><label class="eyebrow" for="ep-model">${esc(tr("modelName"))}</label><input id="ep-model" class="input mono" required value="${esc(p.model)}"></div>
        ${p.endpoint && p.endpoint.api_key_configured ? `<div><label class="eyebrow" for="ep-key">${esc(tr("epKey"))}</label><input id="ep-key" class="input mono" type="password" autocomplete="off" required aria-describedby="ep-key-hint"><p id="ep-key-hint" class="muted small">${esc(tr("epKeyAgain"))}</p></div>` : ""}
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>
    `);
  }

  function openNewDeptModal() {
    openModal(`
      <div class="modal-head"><h2>${esc(tr("mdNewDept"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="dept-form" class="modal-body">
        <div><label class="eyebrow" for="dp-name">${esc(tr("mdDeptName"))}</label><input id="dp-name" class="input" required placeholder="${esc(tr("mdDeptNameHint"))}"></div>
        <div><label class="eyebrow" for="dp-desc">${esc(tr("mdDescOptional"))}</label><input id="dp-desc" class="input" placeholder="${esc(tr("mdDeptDescHint"))}"></div>
        <div>
          <label class="eyebrow" for="dp-desk">${esc(tr("maSandboxOptional"))}</label>
          <select id="dp-desk" class="input">
            <option value="">${esc(tr("wiNoDesk"))}</option>
            ${state.remoteNodes.map((n) => `<option value="${esc(n.id)}">${esc(n.label)}</option>`).join("")}
          </select>
        </div>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>
    `);
  }

  function openNewDesktopVmModal() {
    // Above every port in use, so that a deleted desktop does not make the next one collide.
    // shortcut: a stopped desktop reports no address; let the server pick the port to cover that too.
    const desks = state.desktopContainers.containers || [];
    const nextPort = 1 + Math.max(3000 + desks.length, ...desks.map((d) => Number((/:(\d+)$/.exec(d.url || "") || [])[1]) || 0).filter((p) => p < 30000));
    openModal(`
      <div class="modal-head"><h2>${esc(tr("ixNewVm"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="desktop-vm-form" class="modal-body">
        <div><label class="eyebrow" for="vm-label">${esc(tr("mdDeskName"))}</label><input id="vm-label" class="input" required placeholder="${esc(tr("mdDeskNameHint"))}"></div>
        <div style="display:flex;gap:10px;flex-wrap:wrap">
          <div style="flex:1"><label class="eyebrow" for="vm-cpus">${esc(tr("mdCpus"))}</label><input id="vm-cpus" type="number" min="1" max="16" class="input num" value="2"></div>
          <div style="flex:1"><label class="eyebrow" for="vm-mem">RAM (MB)</label><input id="vm-mem" type="number" min="512" max="32768" step="512" class="input num" value="2048"></div>
          <div style="flex:1"><label class="eyebrow" for="vm-port">${esc(tr("mdPort"))}</label><input id="vm-port" type="number" min="1024" max="65535" class="input num" value="${nextPort}"></div>
        </div>
        <p class="muted small">${tr("mdDeskNote")}</p>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("mdCreateStart"))}</button>
        </div>
      </form>
    `);
  }

  function openNewMachineModal() {
    openModal(`
      <div class="modal-head"><h2>${esc(tr("mdAddMachine"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="machine-form" class="modal-body">
        <div><label class="eyebrow" for="mc-label">${esc(tr("mdMachineLabel"))}</label><input id="mc-label" class="input" required placeholder="${esc(tr("mdMachineHint"))}"></div>
        <p class="muted small">${esc(tr("mdMachineNote"))}</p>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>
    `);
  }

  let cliLoginPollTimer = null;
  function stopCliLoginPoll() {
    if (cliLoginPollTimer) { clearTimeout(cliLoginPollTimer); cliLoginPollTimer = null; }
  }

  // Every new sign-in retires the previous one, so a late answer can neither draw into its dialog nor keep polling.
  let cliLoginFlow = 0;
  async function startCliLoginFlow(profileId) {
    stopCliLoginPoll();
    const flow = ++cliLoginFlow;
    const prof = state.profiles.find((p) => p.id === profileId) || { id: profileId, name: tr("lxCliProfile"), kind: "claude_cli" };
    openModal(`
      <div class="modal-head"><h2>${esc(tr("ixSignInTo", { name: prof.name }))} (${esc(prof.kind)})</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <div id="cli-login-body" class="modal-body">
        <p class="muted">${esc(tr("rmSecureLogin"))}</p>
      </div>
    `);
    try {
      const started = await apiFetch(`/v1/orgs/${state.orgId}/profiles/${profileId}/connections`, { method: "POST" });
      if (flow !== cliLoginFlow) return;
      let conn = started.data;
      let drawnForm = null;
      let phase = "";
      let phaseSince = Date.now();
      const renderProgress = () => {
        const line = document.getElementById("cli-login-progress");
        if (!line) return;
        const next = conn.state === "exchanging" ? "loginChecking" : conn.auth_url ? "loginReady" : "loginStarting";
        if (next !== phase) { phase = next; phaseSince = Date.now(); }
        const secs = Math.floor((Date.now() - phaseSince) / 1000);
        const slow = phase !== "loginReady" && secs >= 30 ? ` · ${tr("loginSlow")}` : "";
        line.textContent = `${tr(phase)} · ${secs} s${slow}${conn.detail ? ` · ${conn.detail}` : ""}`;
      };
      const renderConn = () => {
        const box = document.getElementById("cli-login-body");
        if (!box) { stopCliLoginPoll(); return; }
        if (conn.state === "completed") {
          stopCliLoginPoll();
          delete state.limits[profileId];
          delete state.limitsAsked[profileId];
          box.innerHTML = `
            <div class="chip t-ok" style="padding:10px 14px;font-size:14px">${esc(tr("mdLoggedIn", { name: prof.name }))}</div>
            <p class="muted small">${tr("mdLoginSaved")}</p>
            <div class="modal-foot" style="padding:10px 0 0;border-top:0">
              <button class="btn primary" data-close-modal type="button">${esc(tr("mdFinish"))}</button>
            </div>
          `;
          refreshFromApi();
          return;
        }
        if (conn.state === "failed" || conn.state === "expired" || conn.state === "cancelled") {
          stopCliLoginPoll();
          box.innerHTML = `
            <div class="chip t-bad" style="white-space:normal">${esc(tr("ixSignInFailed"))} (${esc(conn.state)})${conn.error ? `: ${esc(conn.error)}` : ""}</div>
            ${conn.detail ? `<p class="muted small">${esc(conn.detail)}</p>` : ""}
            <p class="muted small">${esc(tr("mdCheckDriver"))}</p>
            <div class="modal-foot" style="padding:10px 0 0;border-top:0">
              <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
              <button class="btn primary" data-cli-login="${esc(profileId)}" type="button">${esc(tr("mdRetry"))}</button>
            </div>
          `;
          return;
        }
        // Redrawing would erase the code being pasted, so redraw only when the sign-in step changes.
        const form = `${conn.auth_url || ""}|${conn.user_code || ""}`;
        if (drawnForm !== null && (conn.state === "exchanging" || form === drawnForm)) {
          renderProgress();
          return;
        }
        drawnForm = form;
        box.innerHTML = `
          <div role="status" style="display:flex;align-items:center;gap:8px"><span class="dots"><i></i><i></i><i></i></span><span id="cli-login-progress" class="muted small"></span></div>
          ${conn.auth_url === "claude-setup-token" ? `
            <p class="muted small" style="margin:0">${esc(tr("cliTokenHelp"))} ${esc(tr("cliNoApiKeys"))}</p>
            <form id="cli-code-form" data-profile-id="${esc(profileId)}" data-conn-id="${esc(conn.id)}" style="display:flex;flex-direction:column;gap:8px">
              <label class="eyebrow" for="cli-auth-code">${esc(tr("cliTokenLabel"))}</label>
              <input id="cli-auth-code" class="input mono" type="password" required placeholder="sk-ant-oat01-..." autocomplete="off">
              <div style="display:flex;gap:8px;justify-content:flex-end">
                <button class="btn sm" data-cli-cancel="${esc(profileId)}:${esc(conn.id)}" type="button">${esc(tr("mdCancel"))}</button>
                <button class="btn primary sm" type="submit">${esc(tr("cliTokenSave"))}</button>
              </div>
            </form>
          ` : conn.auth_url ? `
            <div class="card" style="padding:14px;background:#F9FAFF;display:flex;flex-direction:column;gap:10px">
              <p style="margin:0;font-size:13px">${tr("mdStep1")}</p>
              <a class="btn primary" href="${esc(conn.auth_url)}" target="_blank" rel="noopener noreferrer" style="text-decoration:none;justify-content:center">${esc(tr("mdOpenAuth"))}</a>
              <button class="btn sm" data-copy-text="${esc(conn.auth_url)}" type="button">${esc(tr("copyLink"))}</button>
              ${conn.user_code ? `
                <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding:10px;background:#fff;border:1px solid var(--border-soft);border-radius:8px">
                  <div>
                    <div class="eyebrow">${esc(tr("mdDeviceCode"))}</div>
                    <div class="mono" style="font-size:18px;font-weight:700;letter-spacing:2px">${esc(conn.user_code)}</div>
                  </div>
                  <button class="btn sm" data-copy-text="${esc(conn.user_code)}" type="button">${esc(tr("mdCopyCode"))}</button>
                </div>
              ` : ""}
            </div>
            ${prof.kind === "codex_cli" ? `
              <p class="muted small" style="margin:0">${esc(tr("cliDeviceStep"))}</p>
              <div style="display:flex;justify-content:flex-end">
                <button class="btn sm" data-cli-cancel="${esc(profileId)}:${esc(conn.id)}" type="button">${esc(tr("mdCancel"))}</button>
              </div>
            ` : `
              <form id="cli-code-form" data-profile-id="${esc(profileId)}" data-conn-id="${esc(conn.id)}" style="display:flex;flex-direction:column;gap:8px">
                <label class="eyebrow" for="cli-auth-code">${esc(tr("cliCodeStep"))}</label>
                <input id="cli-auth-code" class="input mono" type="password" placeholder="${esc(tr("cliCodePlaceholder"))}" autocomplete="off">
                ${prof.kind === "claude_cli" ? `<p class="muted small" style="margin:0">${tr("mdRenewNote")}</p>` : ""}
                <div style="display:flex;gap:8px;justify-content:flex-end">
                  <button class="btn sm" data-cli-cancel="${esc(profileId)}:${esc(conn.id)}" type="button">${esc(tr("mdCancel"))}</button>
                  <button class="btn primary sm" type="submit">${esc(tr("mdSaveSend"))}</button>
                </div>
              </form>
            `}
          ` : `
            <p class="muted small">${esc(tr("mdPreparing"))}</p>
            <div style="display:flex;justify-content:flex-end">
              <button class="btn sm" data-cli-cancel="${esc(profileId)}:${esc(conn.id)}" type="button">${esc(tr("mdCancel"))}</button>
            </div>
          `}
        `;
        renderProgress();
      };
      renderConn();
      const poll = async () => {
        if (flow !== cliLoginFlow) return;
        if (!document.getElementById("cli-login-body")) { stopCliLoginPoll(); return; }
        try {
          const next = await apiFetch(`/v1/orgs/${state.orgId}/profiles/${profileId}/connections/${conn.id}`);
          if (flow !== cliLoginFlow) return;
          conn = next.data;
          renderConn();
          if (conn.state === "starting" || conn.state === "waiting" || conn.state === "exchanging") {
            cliLoginPollTimer = setTimeout(poll, 1500);
          }
        } catch (_) {
          if (flow === cliLoginFlow) cliLoginPollTimer = setTimeout(poll, 2500);
        }
      };
      cliLoginPollTimer = setTimeout(poll, 1200);
    } catch (err) {
      if (flow !== cliLoginFlow) return;
      const box = document.getElementById("cli-login-body");
      if (box) {
        box.innerHTML = `
          <div class="chip t-bad" style="white-space:normal">${esc(tr("mdLoginFail", { err: errText(err) }))}</div>
          <p class="muted small">${tr("mdSandboxNote")}</p>
          <div class="modal-foot" style="padding:10px 0 0;border-top:0">
            <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          </div>
        `;
      }
    }
  }

  function openNewAgentModal(presetProfileId) {
    if (!state.profiles.length) {
      openModal(`
        <div class="modal-head"><h2>${esc(tr("newAgent"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
        <div class="modal-body">
          <div class="empty-state">
            <div class="empty-icon">${svgIcon("cpu", 28)}</div>
            <h3>${esc(tr("maNeedProfileTitle"))}</h3>
            <p class="muted small">${esc(tr("rmAddProfileFirst"))}</p>
            <button class="btn primary sm" data-open-profile-modal="" type="button">${svgIcon("plus", 15)} ${esc(tr("maAddFirstProfile"))}</button>
          </div>
        </div>
      `);
      return;
    }
    const defaultProfId = (presetProfileId && state.profiles.some((p) => p.id === presetProfileId))
      ? presetProfileId
      : (state.profiles[0] ? state.profiles[0].id : "");
    openModal(`
      <div class="modal-head"><h2>${esc(tr("newAgent"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="agent-form" class="modal-body">
        <div>
          <label class="eyebrow" for="ag-name">${esc(tr("maAgentName"))}</label>
          <input id="ag-name" class="input" required placeholder="${esc(tr("maNameHint"))}">
        </div>
        <div>
          <label class="eyebrow" for="ag-desc">${esc(tr("wiAgentDesc"))}</label>
          <textarea id="ag-desc" class="input" rows="2" maxlength="1024" placeholder="${esc(tr("maDescHint"))}"></textarea>
          <div class="field-hint">${esc(tr("maDescNote"))}</div>
        </div>
        <div>
          <label class="eyebrow" for="ag-prof">${esc(tr("wiProfile"))}</label>
          <select id="ag-prof" class="input">
            ${state.profiles.map((p) => `<option value="${esc(p.id)}" ${p.id === defaultProfId ? "selected" : ""}>${esc(p.name)} (${esc(fmtDriverKind(p.kind).label)})</option>`).join("")}
          </select>
        </div>
        <div>
          <label class="eyebrow" for="ag-model-sel">${esc(tr("wiProviderModel"))}</label>
          <div id="ag-model-wrap">${renderModelPickerHtml("ag", defaultProfId, "")}</div>
          <div class="field-hint">${esc(tr("rmPickModel"))}</div>
        </div>
        <div style="display:flex;flex-direction:column;gap:6px">
          <label class="eyebrow" for="ag-bk-prof">${esc(tr("backupOptional"))}</label>
          <select id="ag-bk-prof" class="input"><option value="">${esc(tr("backupNoneChoice"))}</option>${state.profiles.map((p) => `<option value="${esc(p.id)}">${esc(p.name)} (${esc(fmtDriverKind(p.kind).label)})</option>`).join("")}</select>
          <div id="ag-bk-model-wrap"></div>
        </div>
        <div>
          <label class="eyebrow" for="ag-effort">${esc(tr("chatEffortTitle"))}</label>
          <select id="ag-effort" class="input">
            <option value="low">${esc(tr("maEffLow"))}</option>
            <option value="medium" selected>${esc(tr("maEffMed"))}</option>
            <option value="high">${esc(tr("maEffHigh"))}</option>
            <option value="max">${esc(tr("maEffMax"))}</option>
          </select>
        </div>
        ${state.remoteNodes.length ? `
          <div>
            <label class="eyebrow" for="ag-desk">${esc(tr("maSandboxOptional"))}</label>
            <select id="ag-desk" class="input">
              <option value="">${esc(tr("wiInherit"))}</option>
              ${state.remoteNodes.map((n) => `<option value="${esc(n.id)}">${esc(n.label)}</option>`).join("")}
            </select>
          </div>
        ` : ""}
        ${(state.vaultsState.vaults || []).length ? `
          <div>
            <span class="eyebrow">${esc(tr("maVaults"))}</span>
            <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">
              ${state.vaultsState.vaults.map((v) => `<label style="display:flex;align-items:center;gap:6px;font-size:13px"><input type="checkbox" name="ag-vaults" value="${esc(v.id)}"> ${esc(v.name)}</label>`).join("")}
            </div>
          </div>
        ` : ""}
        ${(state.catalogItems || []).length ? `
          <div>
            <span class="eyebrow">${esc(tr("wiSkillsPlugins"))}</span>
            <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px;max-height:140px;overflow:auto">
              ${state.catalogItems.map((it) => `<label style="display:flex;align-items:center;gap:6px;font-size:13px"><input type="checkbox" name="ag-catalog" value="${esc(it.id)}"> ${esc(it.name)}</label>`).join("")}
            </div>
          </div>
        ` : ""}
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("maCreateAgent"))}</button>
        </div>
      </form>
    `);
  }

  function openNewTaskModal(presetAgentId) {
    openModal(`
      <div class="modal-head"><h2>${esc(tr("newTask"))}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
      <form id="task-form" class="modal-body">
        <div><label class="eyebrow" for="tk-input">${esc(tr("maTaskDesc"))}</label><textarea id="tk-input" class="input" rows="3" required placeholder="${esc(tr("maTaskHint"))}"></textarea></div>
        <div>
          <label class="eyebrow" for="tk-agent">Agent</label>
          <select id="tk-agent" class="input">
            ${state.agents.map((a) => `<option value="${esc(a.id)}" ${presetAgentId && a.id === presetAgentId ? "selected" : ""}>${esc(a.name)} (${esc(a.model)})</option>`).join("")}
          </select>
        </div>
        <label style="display:flex;align-items:center;gap:8px"><input id="tk-approval" type="checkbox"> ${esc(tr("maRequireApproval"))}</label>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("send"))}</button>
        </div>
      </form>
    `);
  }

  // index.html carries data-i18n (text), data-i18n-ph (placeholder), data-i18n-title and data-i18n-aria keys.
  function applyStaticI18n() {
    if (!document.querySelectorAll) return;
    for (const [attr, set] of [["data-i18n", (el, t) => { el.textContent = t; }], ["data-i18n-ph", (el, t) => el.setAttribute("placeholder", t)],
      ["data-i18n-title", (el, t) => el.setAttribute("title", t)], ["data-i18n-aria", (el, t) => el.setAttribute("aria-label", t)]]) {
      document.querySelectorAll(`[${attr}]`).forEach((el) => set(el, tr(el.getAttribute(attr))));
    }
  }

  function syncLoginScreen() {
    const logged = Boolean(state.token);
    const loginEl = document.getElementById("login-screen");
    const appEl = document.getElementById("app");
    if (loginEl) loginEl.hidden = logged;
    if (appEl) appEl.hidden = !logged;
    const setupForm = document.getElementById("setup-form");
    const mainLoginForm = document.getElementById("main-login-form");
    if (setupForm && mainLoginForm) {
      setupForm.hidden = state.setupInitialized;
      mainLoginForm.hidden = !state.setupInitialized;
    }

    applyStaticI18n();
    const sl = state.lang === "sl";
    const setTxt = (id, v) => { const el = document.getElementById(id); if (el) el.textContent = v; };
    setTxt("btn-login-lang", state.lang.toUpperCase());
    setTxt("login-subtitle", state.setupInitialized
      ? tr("rmSignInTitle")
      : tr("rmFirstRun"));
    setTxt("lbl-lg-user", tr("username"));
    setTxt("lbl-lg-pass", tr("password"));
    setTxt("lbl-lg-mfa-toggle", tr("mfaToggle"));
    setTxt("btn-lg-passkey", tr("passkeySignIn"));
    setTxt("btn-lg-submit", sl ? "Prijava v Botbook" : "Sign in to Botbook");
    setTxt("login-sec-note", tr("securitySub"));
  }

  // Background refreshes rebuild <main>; carry unsent edits, open sections and scroll across them.
  const fieldDefault = (el) => {
    if (el.type === "checkbox" || el.type === "radio") return String(el.defaultChecked);
    if (el.options) return (Array.from(el.options).find((o) => o.defaultSelected) || el.options[0] || { value: "" }).value;
    return el.defaultValue;
  };
  const fieldValue = (el) => (el.type === "checkbox" || el.type === "radio" ? String(el.checked) : el.value);
  const viewKey = () => [state.view, state.selectedWorldNode, state.dashboardAgentId, state.activeRoomId, state.activeSessionId].join("|");

  function captureViewState(main) {
    if (!main || !main.querySelectorAll) return null;
    const fields = Array.from(main.querySelectorAll("input[id], textarea[id], select[id]"))
      .filter((el) => el.id !== "chat-input" && el.type !== "file")
      .map((el) => ({
        id: el.id, def: fieldDefault(el), value: fieldValue(el), focused: el === document.activeElement,
        start: el.selectionStart, end: el.selectionEnd
      }))
      .filter((f) => f.focused || f.value !== f.def);
    return {
      key: main.dataset.viewKey, fields,
      open: Array.from(main.querySelectorAll("details"), (d) => d.open),
      scroll: [main.scrollTop, main.firstElementChild ? main.firstElementChild.scrollTop : 0]
    };
  }

  function restoreViewState(main, saved) {
    if (!main || !main.dataset) return;
    main.dataset.viewKey = viewKey();
    if (!saved || saved.key !== main.dataset.viewKey) return;
    main.querySelectorAll("details").forEach((d, i) => { if (saved.open[i]) d.open = true; });
    for (const f of saved.fields) {
      const el = document.getElementById(f.id);
      // A changed server value wins over a stale local one.
      if (!el || fieldDefault(el) !== f.def) continue;
      if (el.type === "checkbox" || el.type === "radio") el.checked = f.value === "true";
      else if (f.value !== f.def) {
        el.value = f.value;
        if (el.id === "rebind-profile" || el.hasAttribute("data-model-select")) el.dispatchEvent(new Event("change", { bubbles: true }));
        if (el.id === "code-search") el.dispatchEvent(new Event("input", { bubbles: true }));
      }
      if (el.id === "proact-level") syncProactivityFields();
      if (f.focused) {
        el.focus({ preventScroll: true });
        if (typeof f.start === "number") el.setSelectionRange(f.start, f.end);
      }
    }
    main.scrollTop = saved.scroll[0];
    if (main.firstElementChild) main.firstElementChild.scrollTop = saved.scroll[1];
  }

  function render() {
    const previousInput = document.getElementById("chat-input");
    const focusedDraft = previousInput && document.activeElement === previousInput
      ? { key: previousInput.dataset.draftKey, start: previousInput.selectionStart, end: previousInput.selectionEnd } : null;
    const previousScroll = document.getElementById("chat-scroll");
    const scrollPosition = previousScroll ? {
      key: previousInput && previousInput.dataset.draftKey,
      top: previousScroll.scrollTop,
      bottom: previousScroll.scrollHeight - previousScroll.scrollTop - previousScroll.clientHeight < 48
    } : null;
    syncLoginScreen();
    if (!state.token) return;
    if (reconcileChatSession()) loadActiveSessionMessages();
    document.getElementById("app").classList.toggle("noanim", state.noAnim);
    updateHeaderMetrics();
    renderNav();
    const main = document.getElementById("main");
    const savedView = captureViewState(main);
    if (state.view === "main_chat") main.innerHTML = viewMainChat();
    else if (state.view === "chat") main.innerHTML = viewChat();
    else if (state.view === "world") main.innerHTML = viewWorld();
    else if (state.view === "usage") main.innerHTML = viewUsage();
    else if (state.view === "profiles") main.innerHTML = viewProfiles();
    else if (state.view === "tasks") main.innerHTML = viewTasks();
    else if (state.view === "rooms") main.innerHTML = viewRooms();
    else if (state.view === "vaults") main.innerHTML = viewVaultsCatalog();
    else if (state.view === "coding") main.innerHTML = viewCoding();
    else if (state.view === "integrations") main.innerHTML = viewIntegrations();
    else if (state.view === "machines") main.innerHTML = viewMachines();
    else if (state.view === "agent_dashboard") main.innerHTML = viewAgentDashboard();
    else if (state.view === "security") main.innerHTML = viewSecurity();
    else main.innerHTML = viewOverview();
    if (state.view === "world" && !state.worldFitted && fitWorld()) {
      state.worldFitted = true;
      main.innerHTML = viewWorld();
    }
    restoreViewState(main, savedView);
    if (state.view === "chat" || state.view === "main_chat") {
      const input = document.getElementById("chat-input");
      if (input) {
        input.dataset.draftKey = chatDraftKey();
        input.value = state.chatDrafts[input.dataset.draftKey] || "";
        const submit = input.closest("form").querySelector('button[type="submit"]');
        if (submit) submit.disabled = state.chatSending || !currentChatAgentId();
        if (focusedDraft && focusedDraft.key === input.dataset.draftKey) {
          input.focus({ preventScroll: true });
          input.setSelectionRange(focusedDraft.start, focusedDraft.end);
        }
        input.style.height = "auto";
        input.style.height = `${Math.min(input.scrollHeight, 220)}px`;
      }
      const sc = document.getElementById("chat-scroll");
      if (sc) {
        const sameConversation = scrollPosition && input && scrollPosition.key === input.dataset.draftKey;
        sc.scrollTop = sameConversation && !scrollPosition.bottom ? scrollPosition.top : sc.scrollHeight;
      }
    }
  }

  // CLICK HANDLERS
  document.addEventListener("click", async (e) => {
    // The click which ends a drag must not also select the card.
    if (cardDragged && e.target.closest("#world-viewport")) { cardDragged = false; return; }
    if (e.target.closest("[data-world-arrange]")) {
      state.worldPos = {};
      saveWorldPositions();
      state.worldPanX = 0;
      state.worldPanY = 0;
      render();
      return;
    }
    const questionButton = e.target.closest("[data-question-answer]");
    if (questionButton) {
      await answerRoomQuestion(questionButton.getAttribute("data-question-answer"), Number(questionButton.getAttribute("data-answer-index")));
      return;
    }
    const questionPage = e.target.closest("[data-question-page]");
    if (questionPage) {
      const before = questionPage.getAttribute("data-question-page") === "older" ? state.questionsNextBefore : null;
      await loadRoomQuestions(true, before);
      return;
    }
    const navBtn = e.target.closest("[data-nav]");
    if (navBtn) {
      const target = navBtn.getAttribute("data-nav");
      if (target === "more") { openMoreSheet(); return; }
      if (navBtn.hasAttribute("data-close-modal")) closeModal();
      state.view = target;
      saveSession();
      render();
      if (target === "security") loadTrash();
      return;
    }
    if (e.target.closest("[data-close-modal]") || (e.target.id === "modal-root" && !e.target.sticky)) { stopCliLoginPoll(); closeModal(); return; }
    const cliLoginBtn = e.target.closest("[data-cli-login]");
    if (cliLoginBtn && state.token && state.orgId) {
      startCliLoginFlow(cliLoginBtn.getAttribute("data-cli-login"));
      return;
    }
    const cliCancelBtn = e.target.closest("[data-cli-cancel]");
    if (cliCancelBtn && state.token && state.orgId) {
      stopCliLoginPoll();
      const [pid, cid] = (cliCancelBtn.getAttribute("data-cli-cancel") || "").split(":");
      if (pid && cid) {
        apiFetch(`/v1/orgs/${state.orgId}/profiles/${pid}/connections/${cid}`, { method: "DELETE" }).catch(() => {});
      }
      closeModal();
      showToast(tr("toLoginCancelled"));
      return;
    }
    const copyBtn = e.target.closest("[data-copy-text]");
    if (copyBtn) {
      const txt = copyBtn.getAttribute("data-copy-text") || "";
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(txt).then(() => showToast(tr("copied"))).catch(() => showToast(tr("copyFailed")));
      } else {
        // Plain http on a LAN address has no Clipboard API.
        const area = document.createElement("textarea");
        area.value = txt;
        document.body.appendChild(area);
        area.select();
        const ok = document.execCommand("copy");
        area.remove();
        showToast(tr(ok ? "copied" : "copyFailed"));
      }
      return;
    }
    const openDashBtn = e.target.closest("[data-open-agent-dash]");
    if (openDashBtn) {
      const aid = openDashBtn.getAttribute("data-open-agent-dash");
      const ag = state.agents.find((a) => a.id === aid);
      if (!ag) return;
      const doc = (state.token && state.orgId)
        ? await safeGet(`/v1/orgs/${state.orgId}/agents/${ag.id}/dashboard`, { title: "", enabled: false, code: "" })
        : { title: "", enabled: false, code: "" };
      const m = computeMetrics();
      const payload = {
        orgName: state.orgName,
        agent: ag,
        tpm: m.tpm,
        tps: ag.tps || m.avgTps,
        usage5h: m.tokens5h,
        usage7d: m.tokens7d,
        providers: m.providers,
        tasks: state.tasks.filter((t) => t.agentId === ag.id)
      };
      const srcdoc = buildSandboxedReactHtml((doc && doc.code) || reactStarterTemplate(), payload);
      openModal(`
          <div class="modal-head">
            <div style="display:flex;align-items:center;gap:10px">
              <span class="avatar" style="background:${esc(ag.color)};color:#fff;width:32px;height:32px">${esc(ag.name.slice(0, 1))}</span>
              <div><h2 style="font-size:17px">${esc((doc && doc.title) || `${ag.name} · Dashboard`)}</h2><span class="muted small">${esc(ag.model)}</span></div>
            </div>
            <button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button>
          </div>
          <div style="flex:1;min-height:0;padding:12px">
            ${dashboardFrameHtml(srcdoc, tr("lxAgentDashboard"), "height:100%;min-height:0")}
          </div>
      `, { style: "width:min(960px,96vw);height:min(82dvh,760px)" });
      return;
    }
    if (e.target.closest("#btn-dash-template")) {
      state.agentDashboardDoc = Object.assign({}, state.agentDashboardDoc, { code: reactStarterTemplate() });
      render();
      return;
    }
    if (e.target.closest("#btn-dash-preview")) {
      const el = document.getElementById("dash-code");
      if (el) state.agentDashboardDoc = Object.assign({}, state.agentDashboardDoc, { code: el.value });
      render();
      return;
    }
    const limitsBtn = e.target.closest("[data-limits-refresh]");
    if (limitsBtn) { await refreshLimits(limitsBtn.getAttribute("data-limits-refresh")); return; }
    const desksToggle = e.target.closest("[data-world-desks]");
    if (desksToggle) { state.worldDesks = Boolean(desksToggle.checked); render(); return; }
    const worldNode = e.target.closest("[data-world-node]");
    if (worldNode) {
      state.selectedWorldNode = worldNode.getAttribute("data-world-node");
      const changed = state.selectedWorldNode.startsWith("room:") && setActiveRoom(state.selectedWorldNode.slice(5));
      render();
      if (changed) await loadRoomMessages();
      return;
    }
    const zoomBtn = e.target.closest("[data-world-zoom]");
    if (zoomBtn) {
      const v = zoomBtn.getAttribute("data-world-zoom");
      if (v === "reset") { fitWorld(); render(); return; }
      const box = document.getElementById("world-viewport").getBoundingClientRect();
      zoomWorld(state.worldZoom + Number(v), box.left + box.width / 2, box.top + box.height / 2);
      return;
    }
    const sessAgentBtn = e.target.closest("[data-sess-agent]");
    if (sessAgentBtn) {
      state.selectedSessionAgentId = sessAgentBtn.getAttribute("data-sess-agent");
      const first = state.sessions.find((s) => s.agent_id === state.selectedSessionAgentId);
      state.activeSessionId = first ? first.id : null;
      await loadActiveSessionMessages();
      return;
    }
    const selSessBtn = e.target.closest("[data-select-session]");
    if (selSessBtn) {
      state.activeSessionId = selSessBtn.getAttribute("data-select-session");
      await loadActiveSessionMessages();
      return;
    }
    if (e.target.closest("[data-code-add]")) { addTeamGroup(); render(); return; }
    const codeRemove = e.target.closest("[data-code-remove]");
    if (codeRemove) { coding().team.splice(Number(codeRemove.getAttribute("data-code-remove")), 1); state.codingScript = null; saveCoding(); render(); return; }
    if (e.target.closest("[data-code-make]")) {
      state.codingScript = codingScript(coding());
      if (!state.codingScript.error) rememberProject();
      render();
      showScript();
      return;
    }
    const scopeBtn = e.target.closest("[data-code-scope]");
    if (scopeBtn) { state.codeAll = scopeBtn.getAttribute("data-code-scope") === "all"; render(); return; }
    const projectBtn = e.target.closest("[data-code-project]");
    if (projectBtn) {
      const what = projectBtn.getAttribute("data-code-project");
      const slug = projectBtn.getAttribute("data-slug");
      if (what === "new") newProject();
      else if (what === "forget") forgetProject(slug);
      else if (openProject(slug) && what !== "open") state.codingScript = codingScript(coding(), what);
      render();
      if (what === "continue" || what === "resume") showScript();
      return;
    }
    if (e.target.closest("[data-code-download]") && state.codingScript && state.codingScript.script) {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([`${state.codingScript.script}\n`], { type: "text/x-shellscript" }));
      link.download = `botbook-${state.codingScript.slug}.sh`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(link.href);
      return;
    }
    if (e.target.closest("[data-build-mode]")) { state.buildMode = !state.buildMode; state.designMode = false; render(); return; }
    // Design mode stays on, so follow-up changes keep the scene format.
    if (e.target.closest("[data-design-mode]")) { state.designMode = !state.designMode; state.buildMode = false; render(); return; }
    if (designClick(e)) return;
    const planBtn = e.target.closest("[data-plan-apply]");
    if (planBtn && state.token) {
      const taskId = planBtn.getAttribute("data-plan-apply");
      const message = (state.chatMessages || []).find((m) => m.role !== "user" && m.taskId === taskId);
      const plan = message && parsePlan(message.text);
      if (plan && !plan.errors) openModal(planModalHtml(taskId, plan));
      return;
    }
    const removeBtn = e.target.closest("[data-agent-remove]");
    if (removeBtn && state.token) { openModal(removeAgentModalHtml(removeBtn.getAttribute("data-agent-remove"))); return; }
    const historyBtn = e.target.closest("[data-agent-history]");
    if (historyBtn && state.token) { await downloadHistory(historyBtn.getAttribute("data-agent-history")); return; }
    const modeBtn = e.target.closest("[data-chat-mode]");
    if (modeBtn) {
      state.continueSession = modeBtn.getAttribute("data-chat-mode") === "continue" ? state.activeSessionId : null;
      render();
      return;
    }
    const inspectAgBtn = e.target.closest("[data-inspect-agent]");
    if (inspectAgBtn) {
      const aid = inspectAgBtn.getAttribute("data-inspect-agent");
      state.selectedWorldNode = `agent:${aid}`;
      state.view = "world";
      render();
      return;
    }
    const agentAccessBtn = e.target.closest("[data-agent-access]");
    if (agentAccessBtn && state.token) { if (!refuseIncomplete()) openModal(agentAccessModalHtml(agentAccessBtn.getAttribute("data-agent-access"))); return; }
    const userAccessBtn = e.target.closest("[data-user-access]");
    if (userAccessBtn && state.token) { if (!refuseIncomplete()) openModal(userAccessModalHtml(userAccessBtn.getAttribute("data-user-access"))); return; }
    const backupBtn = e.target.closest("[data-agent-backups], [data-backup-add], [data-backup-remove], [data-backup-move], [data-backup-save]");
    if (backupBtn && state.token && state.orgId) { await handleBackupClick(backupBtn); return; }
    if (e.target.closest("[data-backup-paid]")) { if (state.fallbackEditor) state.fallbackEditor.paid = Boolean(e.target.checked); return; }
    const openAgChatBtn = e.target.closest("[data-open-agent-chat]");
    if (openAgChatBtn) {
      await openAgentChat(openAgChatBtn.getAttribute("data-open-agent-chat"));
      return;
    }
    const newAgForProfBtn = e.target.closest("[data-new-agent-for-profile]");
    if (newAgForProfBtn) {
      openNewAgentModal(newAgForProfBtn.getAttribute("data-new-agent-for-profile"));
      return;
    }
    const newTaskForBtn = e.target.closest("[data-new-task-for]");
    if (newTaskForBtn) {
      openNewTaskModal(newTaskForBtn.getAttribute("data-new-task-for"));
      return;
    }
    const filterBtn = e.target.closest("[data-task-filter]");
    if (filterBtn) { state.taskFilter = filterBtn.getAttribute("data-task-filter"); render(); return; }

    const approveBtn = e.target.closest("[data-approve-task]");
    if (approveBtn) {
      const id = approveBtn.getAttribute("data-approve-task");
      if (state.token && state.orgId) {
        try { await apiFetch(`/v1/orgs/${state.orgId}/tasks/${id}/approve`, { method: "POST" }); showToast(tr("toTaskApproved")); await refreshFromApi(); }
        catch (err) { showToast(errText(err)); }
      }
      return;
    }
    const rejectBtn = e.target.closest("[data-reject-task]");
    if (rejectBtn && state.token && state.orgId) {
      const id = rejectBtn.getAttribute("data-reject-task");
      try { await apiFetch(`/v1/orgs/${state.orgId}/tasks/${id}/reject`, { method: "POST" }); showToast(tr("toTaskRejected")); await refreshFromApi(); }
      catch (err) { showToast(errText(err)); }
      return;
    }

    const profBtn = e.target.closest("[data-open-profile-modal]");
    if (profBtn) { openProfileModal(profBtn.getAttribute("data-open-profile-modal")); return; }
    if (e.target.closest("#btn-lm-auto-gpu") && state.token && state.orgId) {
      const detectedVendor = state.ollamaRuntime && state.ollamaRuntime.gpu_vendor && state.ollamaRuntime.gpu_vendor !== "none"
        ? state.ollamaRuntime.gpu_vendor
        : (state.gpuVendor || "amd");
      state.useGpu = true;
      state.gpuVendor = detectedVendor;
      state._gpuVendorTouched = true;
      state.localModelBusy = "runtime";
      render();
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/local-models/runtime/start`, {
          method: "POST",
          body: { use_gpu: true, gpu_vendor: detectedVendor }
        });
        showToast(tr("toAutoOllama", { gpu: detectedVendor.toUpperCase() }));
        setTimeout(() => refreshFromApi(), 4000);
      } catch (err) { showToast(tr("toAutoGpuFail", { err: errText(err) })); }
      finally { state.localModelBusy = null; await refreshFromApi(); }
      return;
    }

    if (e.target.closest("#btn-lm-runtime-start") && state.token && state.orgId) {
      const gpuChk = document.getElementById("chk-ollama-gpu");
      const vendorSel = document.getElementById("sel-ollama-gpu-vendor");
      state.useGpu = gpuChk ? gpuChk.checked : state.useGpu;
      state.gpuVendor = vendorSel ? vendorSel.value : state.gpuVendor;
      state._gpuVendorTouched = true;
      state.localModelBusy = "runtime";
      render();
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/local-models/runtime/start`, {
          method: "POST",
          body: { use_gpu: state.useGpu, gpu_vendor: state.gpuVendor }
        });
        showToast(state.useGpu ? tr("rmOllamaGpu", { gpu: state.gpuVendor.toUpperCase() }) : tr("rmOllamaCpu"));
        setTimeout(() => refreshFromApi(), 4000);
      } catch (err) { showToast(tr("toOllamaFail", { err: errText(err) })); }
      finally { state.localModelBusy = null; await refreshFromApi(); }
      return;
    }

    if (e.target.closest("#btn-lm-runtime-stop") && state.token && state.orgId) {
      state.localModelBusy = "runtime";
      render();
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/local-models/runtime/stop`, { method: "POST" });
        showToast(tr("toOllamaStopped"));
      } catch (err) { showToast(errText(err)); }
      finally { state.localModelBusy = null; await refreshFromApi(); }
      return;
    }

    if (e.target.closest("#btn-add-passkey") && state.token && state.orgId) {
      if (!window.isSecureContext || !navigator.credentials || !navigator.credentials.create) {
        showToast(tr("toPasskeyHttps"));
        return;
      }
      const passInput = document.getElementById("passkey-pass"), codeInput = document.getElementById("passkey-code");
      const password = passInput?.value || "";
      const code = (codeInput?.value || "").trim();
      if (!password) { showToast(tr("passkeyNeedPassword")); passInput?.focus?.(); return; }
      const label = window.prompt(tr("lxNamePasskey"), tr("lxMyPasskey"));
      if (!label || !label.trim()) return;
      try {
        const begin = await apiFetch(`/v1/orgs/${state.orgId}/auth/passkeys/register/begin`, { method: "POST" });
        const d = begin.data;
        const cred = await navigator.credentials.create({
          publicKey: {
            challenge: b64uToBytes(d.challenge),
            rp: { name: "Botbook", id: window.location.hostname },
            user: { id: b64uToBytes(d.user_id), name: d.user_name, displayName: d.user_name },
            pubKeyCredParams: [{ type: "public-key", alg: -7 }],
            excludeCredentials: (d.existing_credential_ids || []).map((id) => ({ type: "public-key", id: b64uToBytes(id) })),
            authenticatorSelection: { userVerification: "required" },
            timeout: 60000
          }
        });
        if (!cred || !cred.response || typeof cred.response.getPublicKey !== "function") {
          throw new Error(tr("rmNoPubKey"));
        }
        const spki = cred.response.getPublicKey();
        if (!spki) throw new Error(tr("rmNoPasskeyKey"));
        await apiFetch(`/v1/orgs/${state.orgId}/auth/passkeys/register/finish`, {
          method: "POST",
          body: {
            label: label.trim(),
            credential_id: bytesToB64u(cred.rawId),
            public_key_spki_b64: bytesToB64u(spki),
            client_data_json_b64: bytesToB64u(cred.response.clientDataJSON),
            password,
            ...(code ? { code } : {})
          }
        });
        if (passInput) passInput.value = "";
        if (codeInput) codeInput.value = "";
        showToast(tr("toPasskeyAdded"));
        await refreshFromApi();
      } catch (err) {
        showToast(err.message === "second_factor_required" ? tr("passkeyNeedCode") : err.message === "unauthorized" ? tr("passkeyDenied") : `Passkey napaka: ${errText(err)}`);
      }
      return;
    }

    const delPkBtn = e.target.closest("[data-delete-passkey]");
    if (delPkBtn && state.token && state.orgId) {
      const id = delPkBtn.getAttribute("data-delete-passkey");
      if (!confirmDestructive("confirmPasskeyDelete", labelIn(state.passkeys, id))) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/auth/passkeys/${encodeURIComponent(id)}`, { method: "DELETE" });
        showToast(tr("toPasskeyRemoved"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.closest("#btn-lg-passkey")) {
      const username = (document.getElementById("lg-user")?.value || "").trim();
      const password = document.getElementById("lg-pass")?.value || "";
      const errBox = document.getElementById("login-error");
      const fail = (text) => { if (errBox) { errBox.textContent = text; errBox.hidden = false; } };
      if (errBox) { errBox.hidden = true; errBox.textContent = ""; }
      const devices = trustedDevices();
      const device = password ? "" : (devices[username] || "");
      if (!username) { fail(tr("passkeyNeedUser")); return; }
      if (!password && !device) { fail(tr("passkeyFirstTime")); return; }
      if (!window.isSecureContext || !navigator.credentials || !navigator.credentials.get) {
        fail(tr("passkeyHttps"));
        return;
      }
      try {
        const begin = await apiFetch("/v1/auth/passkey/begin", { method: "POST", body: { username } });
        const d = begin.data;
        const assertion = await navigator.credentials.get({
          publicKey: {
            challenge: b64uToBytes(d.challenge),
            rpId: window.location.hostname,
            allowCredentials: (d.allow_credential_ids || []).map((id) => ({ type: "public-key", id: b64uToBytes(id) })),
            userVerification: "required",
            timeout: 60000
          }
        });
        const res = await apiFetch("/v1/auth/passkey/finish", {
          method: "POST",
          body: {
            username,
            ...(password ? { password } : { device }),
            credential_id: bytesToB64u(assertion.rawId),
            authenticator_data_b64: bytesToB64u(assertion.response.authenticatorData),
            client_data_json_b64: bytesToB64u(assertion.response.clientDataJSON),
            signature_b64: bytesToB64u(assertion.response.signature)
          }
        });
        const issued = res.headers.get("x-trusted-device");
        if (issued) rememberDevice(username, issued);
        state.token = res.data.token;
        state.orgId = res.headers.get("x-organization-id");
        state.userName = username;
        document.getElementById("lg-pass").value = "";
        showToast(tr(password ? "passkeyTrusted" : "passkeySignedIn"));
        state.view = "main_chat";
        saveSession();
        await refreshFromApi();
        startSse();
      } catch (err) {
        if (device && err.status === 401) {
          rememberDevice(username, "");
          fail(tr("passkeyDeviceGone"));
        } else {
          fail(`${tr("passkeyFailed")}: ${errText(err)}`);
        }
      }
      return;
    }

    if (e.target.closest("#btn-totp-enroll") && state.token && state.orgId) {
      const password = document.getElementById("totp-enroll-pass")?.value || "";
      if (!password) { showToast(tr("toEnterPassword")); return; }
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/auth/totp/enroll`, { method: "POST", body: { password } });
        state.totpEnrollment = res.data;
        render();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.closest("#btn-totp-confirm") && state.token && state.orgId) {
      const password = document.getElementById("totp-confirm-pass")?.value || "";
      const code = (document.getElementById("totp-confirm-code")?.value || "").trim();
      if (!password || !code) { showToast(tr("toEnterPasswordCode")); return; }
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/auth/totp/confirm`, { method: "POST", body: { password, code } });
        if (res.data?.authentication?.token) {
          state.token = res.data.authentication.token;
          saveSession();
          // The open stream belongs to the replaced token and stops by itself.
          startSse();
        }
        state.totpEnrollment = null;
        const codes = res.data?.recovery_codes || [];
        showToast(tr("totpEnabled"), "ok");
        if (codes.length) openModal(recoveryCodesModalHtml(codes), { sticky: true });
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const lettaLinksBtn = e.target.closest("[data-letta-links]");
    if (lettaLinksBtn && state.letta) {
      const server = state.letta.servers.find((x) => x.id === lettaLinksBtn.getAttribute("data-letta-links"));
      if (server) openModal(lettaLinksModalHtml(server));
      return;
    }
    const lettaEditBtn = e.target.closest("[data-letta-edit]");
    if (lettaEditBtn && state.letta) {
      const server = state.letta.servers.find((x) => x.id === lettaEditBtn.getAttribute("data-letta-edit"));
      if (server) openModal(lettaEditModalHtml(server));
      return;
    }
    const lettaDelBtn = e.target.closest("[data-letta-del]");
    if (lettaDelBtn && state.token && state.orgId) {
      if (!confirmDestructive("confirmLettaDelete", labelIn(state.letta && state.letta.servers, lettaDelBtn.getAttribute("data-letta-del")))) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/letta/${lettaDelBtn.getAttribute("data-letta-del")}`, { method: "DELETE" });
        showToast(tr("lettaRemoved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const pluginById = (id) => state.plugins && state.plugins.plugins.find((x) => x.id === id);
    const pluginLinksBtn = e.target.closest("[data-plugin-links]");
    if (pluginLinksBtn && state.plugins) {
      const plugin = pluginById(pluginLinksBtn.getAttribute("data-plugin-links"));
      if (plugin) openModal(pluginLinksModalHtml(plugin));
      return;
    }
    const pluginEditBtn = e.target.closest("[data-plugin-edit]");
    if (pluginEditBtn && state.plugins) {
      const plugin = pluginById(pluginEditBtn.getAttribute("data-plugin-edit"));
      if (plugin) openModal(pluginEditModalHtml(plugin));
      return;
    }
    const pluginToggleBtn = e.target.closest("[data-plugin-toggle]");
    if (pluginToggleBtn && state.token && state.orgId) {
      const plugin = pluginById(pluginToggleBtn.getAttribute("data-plugin-toggle"));
      if (plugin) {
        try {
          await apiFetch(`/v1/orgs/${state.orgId}/plugins/${plugin.id}`, { method: "PUT", body: { enabled: !plugin.enabled } });
          showToast(tr("pluginSaved")); await refreshFromApi();
        } catch (err) { showToast(errText(err)); }
      }
      return;
    }
    const pluginDelBtn = e.target.closest("[data-plugin-del]");
    if (pluginDelBtn && state.token && state.orgId) {
      if (!confirmDestructive("confirmPluginDelete", labelIn(state.plugins && state.plugins.plugins, pluginDelBtn.getAttribute("data-plugin-del")))) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/plugins/${pluginDelBtn.getAttribute("data-plugin-del")}`, { method: "DELETE" });
        showToast(tr("pluginRemoved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const editVaultBtn = e.target.closest("[data-edit-vault]");
    if (editVaultBtn && state.token && state.orgId) {
      const vid = editVaultBtn.getAttribute("data-edit-vault");
      const v = (state.vaultsState.vaults || []).find((x) => x.id === vid);
      if (!v) return;
      openModal(`
        <div class="modal-head"><h2>${esc(tr("ixVaultAccess"))}: ${esc(v.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
        <form id="vault-assign-form" data-vault-id="${esc(v.id)}" class="modal-body">
          <div>
            <label class="eyebrow" for="va-mode">${esc(tr("rmAccessMode"))}</label>
            <select id="va-mode" class="input">
              <option value="read_write" ${v.access_mode !== "read_only" ? "selected" : ""}>${esc(tr("vtOptRw"))}</option>
              <option value="read_only" ${v.access_mode === "read_only" ? "selected" : ""}>${esc(tr("vtOptRo"))}</option>
            </select>
          </div>
          <div>
            <span class="eyebrow">${esc(tr("lyAgentsWithAccess"))}</span>
            <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">
              ${state.agents.map((a) => `<label style="display:flex;align-items:center;gap:6px"><input type="checkbox" name="va-agents" value="${esc(a.id)}" ${(v.assigned_agent_ids || []).includes(a.id) ? "checked" : ""}> ${esc(a.name)}</label>`).join("")}
            </div>
          </div>
          ${state.departments.length ? `
            <div>
              <span class="eyebrow">${esc(tr("lyDeptsWithAccess"))}</span>
              <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">
                ${state.departments.map((d) => `<label style="display:flex;align-items:center;gap:6px"><input type="checkbox" name="va-depts" value="${esc(d.id)}" ${(v.assigned_department_ids || []).includes(d.id) ? "checked" : ""}> ${esc(d.name)}</label>`).join("")}
              </div>
            </div>
          ` : ""}
          <div class="modal-foot" style="padding:10px 0 0;border-top:0">
            <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
            <button class="btn primary" type="submit">${esc(tr("save"))}</button>
          </div>
        </form>
      `);
      return;
    }

    const delVaultBtn = e.target.closest("[data-del-vault]");
    if (delVaultBtn && state.token && state.orgId) {
      const vid = delVaultBtn.getAttribute("data-del-vault");
      if (!confirmDestructive("confirmVaultDelete", labelIn(state.vaultsState.vaults, vid))) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/vaults/${vid}`, { method: "DELETE" });
        showToast(tr("toVaultRemoved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const editCatBtn = e.target.closest("[data-edit-catalog]");
    if (editCatBtn && state.token && state.orgId) {
      const cid = editCatBtn.getAttribute("data-edit-catalog");
      const it = (state.catalogItems || []).find((x) => x.id === cid);
      if (!it) return;
      openModal(`
        <div class="modal-head"><h2>${esc(tr("ixAssign"))}: ${esc(it.name)}</h2><button class="btn ghost icon" data-close-modal type="button" aria-label="${esc(tr("close"))}">${svgIcon("x", 18)}</button></div>
        <form id="catalog-assign-form" data-catalog-id="${esc(it.id)}" class="modal-body">
          <div>
            <span class="eyebrow">${esc(tr("lyAssignedAgents"))}</span>
            <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">
              ${state.agents.map((a) => `<label style="display:flex;align-items:center;gap:6px"><input type="checkbox" name="ca-agents" value="${esc(a.id)}" ${(it.assigned_agent_ids || []).includes(a.id) ? "checked" : ""}> ${esc(a.name)}</label>`).join("")}
            </div>
          </div>
          ${state.departments.length ? `
            <div>
              <span class="eyebrow">${esc(tr("lyAssignedDepts"))}</span>
              <div style="display:flex;flex-direction:column;gap:4px;margin-top:4px">
                ${state.departments.map((d) => `<label style="display:flex;align-items:center;gap:6px"><input type="checkbox" name="ca-depts" value="${esc(d.id)}" ${(it.assigned_department_ids || []).includes(d.id) ? "checked" : ""}> ${esc(d.name)}</label>`).join("")}
              </div>
            </div>
          ` : ""}
          <div class="modal-foot" style="padding:10px 0 0;border-top:0">
            <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
            <button class="btn primary" type="submit">${esc(tr("save"))}</button>
          </div>
        </form>
      `);
      return;
    }

    const delCatBtn = e.target.closest("[data-del-catalog]");
    if (delCatBtn && state.token && state.orgId) {
      const cid = delCatBtn.getAttribute("data-del-catalog");
      if (!confirmDestructive("confirmCatalogDelete", labelIn(state.catalogItems, cid))) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/catalog/${cid}`, { method: "DELETE" });
        showToast(tr("toLibRemoved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const lmBtn = e.target.closest("[data-lm-action]");
    if (lmBtn && state.token && state.orgId) {
      const action = lmBtn.getAttribute("data-lm-action");
      const id = lmBtn.getAttribute("data-lm-id");
      const restore = setButtonBusy(lmBtn, action === "install" ? tr("rmPullStart") : action === "start" ? tr("rmLoadVram") : tr("rmShutting"));
      state.localModelBusy = id;
      showToast(action === "install" ? tr("rmPullBegin") : action === "start" ? tr("rmLoadModel") : tr("rmFreeVram"), "info");
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/local-models/${id}/${action}`, { method: "POST" });
        showToast(
          action === "install"
            ? tr("rmPullBg")
            : action === "start"
              ? tr("rmLoaded")
              : tr("rmUnloaded"),
          "ok"
        );
      } catch (err) {
        showToast(errText(err), "bad");
      } finally {
        restore();
        state.localModelBusy = null;
        refreshFromApi();
      }
      return;
    }
    const epEditBtn = e.target.closest("[data-edit-endpoint]");
    if (epEditBtn) { openEndpointEditModal(epEditBtn.getAttribute("data-edit-endpoint")); return; }
    if (e.target.closest("#btn-new-dept")) { openNewDeptModal(); return; }
    if ((e.target.closest("#btn-create-backup") || e.target.closest("#btn-create-backup-2")) && state.token && state.orgId) {
      try {
        showToast(tr("toBackupCreating"));
        await apiFetch(`/v1/orgs/${state.orgId}/backups`, { method: "POST" });
        showToast(tr("toBackupDone"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }
    if (e.target.closest("#btn-new-desktop-vm")) { openNewDesktopVmModal(); return; }
    const openDesk = e.target.closest("[data-desktop-open]");
    if (openDesk && state.token && state.orgId) { await openDesktop(openDesk.getAttribute("data-vm-name")); return; }
    const vmActBtn = e.target.closest("[data-vm-act]");
    if (vmActBtn && state.token && state.orgId) {
      const action = vmActBtn.getAttribute("data-vm-act");
      const name = vmActBtn.getAttribute("data-vm-name");
      const repair = vmActBtn.hasAttribute("data-vm-repair");
      const expose = action === "expose";
      if (action === "delete" && !confirmDestructive("confirmDesktopDelete", name)) return;
      const verb = expose ? tr("desktopExposed") : repair ? tr("desktopRepairing") : action === "start" ? tr("pfStarting") : action === "stop" ? tr("rmStopping") : tr("rmDeleting");
      const restore = setButtonBusy(vmActBtn, verb);
      try {
        showToast(`${verb} (${name.replace(/^botbook-desktop-/, "")})`, "info");
        await apiFetch(`/v1/orgs/${state.orgId}/desktop-containers/${name}/${action}`, { method: "POST" });
        showToast(expose ? tr("desktopExposed") : repair ? tr("desktopRepaired") : tr(action === "start" ? "ixVmStarting" : action === "stop" ? "ixVmStopped" : "ixVmDeleted"), "ok");
        refreshFromApi();
      } catch (err) {
        restore();
        showToast(errText(err), "bad");
      }
      return;
    }
    if (e.target.closest("#btn-new-machine")) { openNewMachineModal(); return; }
    if (e.target.closest("#btn-new-agent") || e.target.closest("#btn-topbar-new-agent")) { openNewAgentModal(); return; }
    if (e.target.closest("#btn-new-task")) { openNewTaskModal(); return; }
    const revNode = e.target.closest("[data-revoke-node]");
    if (revNode && state.token && state.orgId) {
      const nid = revNode.getAttribute("data-revoke-node");
      if (!confirmDestructive("confirmNodeRevoke", labelIn(state.remoteNodes, nid))) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/remote-desktop/nodes/${nid}/revoke`, { method: "POST" });
        showToast(tr("toMachineRevoked"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const newSessBtn = e.target.closest("#btn-new-session");
    if (newSessBtn && state.token && state.orgId) {
      const forAgent = newSessBtn.getAttribute("data-for-agent") || (state.agents[0] ? state.agents[0].id : null);
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/sessions`, {
          method: "POST",
          body: { title: tr("newTaskMode"), agent_id: forAgent, shared: false }
        });
        state.activeSessionId = res.data.id;
        state.chatMessages = [];
        state.messagesSessionId = res.data.id;
        showToast(tr("toSessionCreated"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.closest("#btn-new-room") && state.token && state.orgId) {
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/collaboration/rooms`, {
          method: "POST",
          body: { name: tr("roomsDefaultName", { n: state.rooms.length + 1 }), members: state.agents.map((a) => a.id) }
        });
        setActiveRoom(res.data.id);
        showToast(tr("roomsCreated"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.closest("[data-proact-restore]")) {
      const level = document.getElementById("proact-level").value;
      if (level !== "off") document.getElementById("proact-text").value = tr(`proactDefault_${level}`);
      return;
    }

    const selRoom = e.target.closest("[data-select-room]");
    if (selRoom) {
      if (setActiveRoom(selRoom.getAttribute("data-select-room"))) render();
      await refreshFromApi();
      return;
    }

    const schedBtn = e.target.closest("[data-toggle-sched]");
    if (schedBtn && state.token && state.orgId) {
      const sid = schedBtn.getAttribute("data-toggle-sched");
      const enabled = schedBtn.getAttribute("data-sched-next") === "1";
      const schedule = state.scheduledTasks.find((item) => item.id === sid);
      if (!schedule) return;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/scheduled-agent-tasks/${sid}/enabled`, { method: "PUT", body: { enabled, expected_revision: schedule.revision } });
        showToast(enabled ? tr("worldSchedOnToast") : tr("worldSchedOffToast"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    const consentBtn = e.target.closest("[data-enable-claude-consent]");
    if (consentBtn && state.token && state.orgId) {
      const pid = consentBtn.getAttribute("data-enable-claude-consent");
      const restore = setButtonBusy(consentBtn, tr("rmEnabling"));
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/profiles/${pid}/consent`, {
          method: "POST",
          body: { subscription_opt_in: true }
        });
        delete state.profileRuntimeCache[pid];
        showToast(tr("toClaudeEnabled"), "ok");
        await refreshFromApi();
      } catch (err) {
        restore();
        showToast(errText(err), "bad");
      }
      return;
    }

    const rtBtn = e.target.closest("[data-check-runtime]");
    if (rtBtn && state.token && state.orgId) {
      const pid = rtBtn.getAttribute("data-check-runtime");
      const restore = setButtonBusy(rtBtn, tr("lzChecking"));
      try {
        const rt = await apiFetch(`/v1/orgs/${state.orgId}/profiles/${pid}/runtime`);
        const prof = state.profiles.find((p) => p.id === pid);
        const nextStatus = (rt.data && rt.data.execution_available) ? "ready" : ((rt.data && rt.data.unavailable_reason) || "unavailable");
        const dk = fmtDriverKind(prof ? prof.kind : "");
        const nextNote = nextStatus === "ready" ? `${dk.label} · povezan` : `${dk.label} · ${fmtProfileStatus(nextStatus).label}`;
        state.profileRuntimeCache[pid] = { status: nextStatus, note: nextNote };
        if (prof) {
          prof.status = nextStatus;
          prof.note = nextNote;
        }
        const st = fmtProfileStatus(nextStatus);
        showToast(st.ready ? tr("lzProfileReady", { name: prof ? prof.name : tr("lzProfile") }) : `${prof ? prof.name : tr("lzProfile")}: ${st.label}`, st.ready ? "ok" : "info");
        render();
      } catch (err) {
        restore();
        showToast(errText(err), "bad");
      }
      return;
    }

    const revBtn = e.target.closest("[data-revoke-token]");
    if (revBtn && state.token && state.orgId) {
      const tid = revBtn.getAttribute("data-revoke-token");
      if (!confirmDestructive("confirmTokenRevoke", tid.slice(0, 12))) return;
      try { await apiFetch(`/v1/orgs/${state.orgId}/tokens/${tid}`, { method: "DELETE" }); showToast(tr("toTokenRevoked")); await refreshFromApi(); }
      catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.closest("#btn-login-lang")) { switchLang(); render(); return; }
    if (e.target.closest("#btn-nav-toggle")) { state.navCollapsed = !state.navCollapsed; renderNav(); return; }
    if (e.target.closest("#bg-activity-pill")) {
      if (state.bgActivityTargetView === "chat" && state.bgActivityAgent) { await openAgentChat(state.bgActivityAgent); return; }
      state.view = state.bgActivityTargetView || "profiles"; render(); return;
    }
    if (e.target.closest("#btn-tpm-pill")) { state.view = "usage"; render(); return; }
    if (e.target.closest("#btn-anim-toggle")) { state.noAnim = !state.noAnim; showToast(state.noAnim ? tr("animOff") : tr("animOn")); render(); return; }
    if (e.target.closest("#btn-lang")) { switchLang(); render(); return; }
    if (e.target.closest("#btn-auth")) {
      if (!state.token) { render(); return; }
      state.view = "security"; render(); loadTrash(); return;
    }
    if (e.target.closest("#btn-refresh-usage")) { if (state.token) await refreshFromApi(); else render(); return; }
    if (e.target.closest("#btn-fresh-start")) { openModal(freshStartModalHtml()); return; }
    if (e.target.closest("#btn-trash-group")) { openModal(trashGroupModalHtml()); return; }
    const restoreBtn = e.target.closest("[data-trash-restore]");
    if (restoreBtn && state.token) {
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/trash/agents/${restoreBtn.getAttribute("data-trash-restore")}/restore`, { method: "POST" });
        showToast(tr("trashRestored"), "ok");
        await refreshFromApi();
        await loadTrash();
      } catch (err) { showToast(errText(err), "bad"); }
      return;
    }
    if (e.target.closest("#btn-logout")) {
      const tok = state.token;
      const oid = state.orgId;
      stopSse(); clearSession();
      if (tok && oid) {
        fetch(`/v1/orgs/${oid}/auth/logout`, { method: "POST", headers: { Authorization: `Bearer ${tok}` }, credentials: "omit" }).catch(() => {});
      }
      showToast(tr("toSignedOut")); render();
    }
  });

  document.addEventListener("change", async (e) => {
    if (e.target && e.target.id === "dash-agent-select") {
      state.dashboardAgentId = e.target.value;
      state.agentDashboardLoadedFor = null;
      render();
    }
    if (e.target && e.target.hasAttribute("data-assign-desk") && state.token && state.orgId) {
      const key = e.target.getAttribute("data-assign-desk");
      const nodeId = e.target.value || null;
      const [kind, id] = key.split(":");
      const url = kind === "dept"
        ? `/v1/orgs/${state.orgId}/departments/${id}/sandbox-node`
        : `/v1/orgs/${state.orgId}/agents/${id}/sandbox-node`;
      try {
        await apiFetch(url, { method: "PUT", body: { node_id: nodeId } });
        showToast(tr("toDeskSaved"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
    }
    if (e.target && e.target.id === "main-agent-select") {
      state.mainChatAgentId = e.target.value;
      try { localStorage.setItem("botbook_main_agent_id", state.mainChatAgentId); } catch (_) {}
      showToast(tr("toMainAgentSaved"));
    }
    if (e.target && e.target.id === "session-select" && e.target.value) {
      state.activeSessionId = e.target.value;
      await refreshFromApi();
    }
  });

  // SUBMIT HANDLERS
  document.addEventListener("submit", async (e) => {
    if (FULL_SET_FORMS.includes(e.target.id) && refuseIncomplete()) { e.preventDefault(); return; }
    if (e.target.id === "chat-form") {
      e.preventDefault();
      if (state.chatSending || !state.token || !state.orgId) return;
      const input = document.getElementById("chat-input");
      const text = (input.value || "").trim();
      if (!text) return;
      const content = state.buildMode ? buildMessage(text) : state.designMode ? designMessage(text) : text;
      const builder = Boolean(state.buildMode && state.actor && state.actor.scope === "admin");
      const targetAgentId = e.target.getAttribute("data-target-agent");
      const targetAgent = state.agents.find((a) => a.id === targetAgentId);
      if (!targetAgent) return;
      const token = state.token, org = state.orgId;
      const draftKey = input.dataset.draftKey || chatDraftKey();
      // A failed send keeps its session, key and exact body: the same text again is a retry, not a new task.
      const mode = state.buildMode ? "build" : state.designMode ? "design" : "";
      const failed = state.chatSendRetries[state.activeSessionId];
      const boundSession = (failed && failed.text === text && state.sessions.find((s) => s.id === state.activeSessionId && s.agent_id === targetAgentId))
        || reusableSession(targetAgentId);
      let sessionId = boundSession ? boundSession.id : null;
      state.chatSending = true;
      input.value = "";
      state.chatDrafts[draftKey] = "";
      render();
      try {
        if (!sessionId) {
          const s = await apiFetch(`/v1/orgs/${org}/sessions`, {
            method: "POST",
            body: { title: sessionTitle(text), agent_id: targetAgentId, shared: false }
          });
          if (token !== state.token || org !== state.orgId) return;
          sessionId = s.data.id;
          state.sessions.unshift(s.data);
          const sessionDraftKey = `${targetAgentId}:${sessionId}`;
          state.chatDrafts[sessionDraftKey] = state.chatDrafts[draftKey] || "";
          state.chatDrafts[draftKey] = "";
          const liveInput = document.getElementById("chat-input");
          if (liveInput && liveInput.dataset.draftKey === draftKey) liveInput.dataset.draftKey = sessionDraftKey;
          if (currentChatAgentId() === targetAgentId) {
            state.activeSessionId = sessionId;
            state.chatMessages = [];
            state.messagesSessionId = null;
          }
        }
        const previousSend = state.chatSendRetries[sessionId];
        const submission = previousSend && previousSend.text === text && previousSend.mode === mode ? previousSend
          : { text, mode, key: `ui-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
            body: { content, approval: false, deferrable: false, ...(builder ? { setup_builder: true } : {}) } };
        state.chatSendRetries[sessionId] = submission;
        const sentTask = await apiFetch(`/v1/orgs/${org}/sessions/${sessionId}/messages`, {
          method: "POST",
          headers: { "Idempotency-Key": submission.key },
          body: submission.body
        });
        if (token !== state.token || org !== state.orgId) return;
        state.buildMode = false;
        delete state.chatSendRetries[sessionId];
        if (state.activeSessionId === sessionId && currentChatAgentId() === targetAgentId) {
          startChatThinking(targetAgent, sessionId, sentTask.data && sentTask.data.id);
        }
        refreshFromApi();
      } catch (err) {
        if (token !== state.token || org !== state.orgId) return;
        // Keep failed content with its original conversation, including a newly created session.
        const key = `${targetAgentId}:${sessionId || "new"}`;
        const nextDraft = state.chatDrafts[key] || state.chatDrafts[draftKey] || "";
        const restored = nextDraft && nextDraft !== text ? `${text}\n\n${nextDraft}` : text;
        state.chatDrafts[key] = restored;
        state.chatDrafts[draftKey] = restored;
        showToast(errText(err), "bad");
      } finally {
        if (token === state.token && org === state.orgId) {
          state.chatSending = false;
          render();
        }
      }
      return;
    }

    if (e.target.id === "setup-form") {
      e.preventDefault();
      const organization = document.getElementById("su-org").value.trim();
      const username = document.getElementById("su-user").value.trim();
      const password = document.getElementById("su-pass").value;
      const pass2 = document.getElementById("su-pass2").value;
      const errBox = document.getElementById("login-error");
      if (errBox) { errBox.hidden = true; errBox.textContent = ""; }
      if (password !== pass2) {
        if (errBox) { errBox.textContent = tr("ixPassMismatch"); errBox.hidden = false; }
        return;
      }
      try {
        const res = await apiFetch("/v1/setup/initialize", { method: "POST", body: { organization, username, password, setup_token: document.getElementById("su-token").value.trim() } });
        state.token = res.data.token;
        state.orgId = res.data.organization_id;
        state.userName = username;
        state.setupInitialized = true;
        showToast(tr("toOrgCreated"));
        state.view = "main_chat";
        saveSession();
        await refreshFromApi();
        startSse();
      } catch (err) {
        if (errBox) { errBox.textContent = tr("rmSetupError", { err: errText(err) }); errBox.hidden = false; }
      }
      return;
    }

    if (e.target.id === "add-user-form" && state.token && state.orgId) {
      e.preventDefault();
      const username = document.getElementById("nu-name").value.trim();
      const password = document.getElementById("nu-pass").value;
      const role = document.getElementById("nu-role").value;
      const scope = document.getElementById("nu-scope").value;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/users`, { method: "POST", body: { username, password, role, scope } });
        document.getElementById("nu-name").value = "";
        document.getElementById("nu-pass").value = "";
        showToast(tr("toUserAdded", { name: username, role }));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "main-login-form" || e.target.id === "login-form") {
      e.preventDefault();
      const isMain = e.target.id === "main-login-form";
      const username = document.getElementById(isMain ? "lg-user" : "f-user").value.trim();
      const password = document.getElementById(isMain ? "lg-pass" : "f-pass").value;
      const code = document.getElementById(isMain ? "lg-mfa" : "f-mfa").value.trim();
      const errBox = document.getElementById("login-error");
      const submitBtn = document.getElementById("btn-lg-submit");
      if (errBox) { errBox.hidden = true; errBox.textContent = ""; }
      if (submitBtn && isMain) submitBtn.disabled = true;
      try {
        const res = await apiFetch("/v1/auth/login", { method: "POST", body: code ? { username, password, code } : { username, password } });
        state.token = res.data.token;
        state.orgId = res.headers.get("x-organization-id");
        state.userName = username;
        state.activeSessionId = null;
        setActiveRoom(null);
        if (isMain) document.getElementById("lg-pass").value = "";
        showToast(tr("signedIn"));
        state.view = "overview";
        saveSession();
        await refreshFromApi();
        startSse();
      } catch (err) {
        const needsSecond = err.message === "second_factor_required";
        if (errBox && isMain) {
          errBox.textContent = needsSecond ? tr("secondFactorNeeded") : `${tr("signInFailed")}: ${errText(err)}`;
          errBox.hidden = false;
        }
        if (needsSecond && isMain) {
          const details = document.getElementById("lg-mfa-details");
          if (details) details.open = true;
          document.getElementById("btn-lg-passkey")?.focus?.();
        }
        showToast(needsSecond ? tr("secondFactorNeeded") : errText(err));
      } finally {
        if (submitBtn && isMain) submitBtn.disabled = false;
      }
      return;
    }

    if (e.target.id === "ollama-custom-pull-form" && state.token && state.orgId) {
      e.preventDefault();
      const inp = document.getElementById("ollama-custom-tag");
      const model = (inp && inp.value || "").trim();
      if (!model) return;
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("rmPullStart"));
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/local-models/pull`, { method: "POST", body: { model } });
        if (inp) inp.value = "";
        showToast(tr("toPullBg", { model }), "ok");
        refreshFromApi();
      } catch (err) { showToast(tr("toPullErr", { err: errText(err) }), "bad"); }
      finally { restore(); }
      return;
    }

    if (e.target.id === "cli-code-form" && state.token && state.orgId) {
      e.preventDefault();
      const pid = e.target.getAttribute("data-profile-id");
      const cid = e.target.getAttribute("data-conn-id");
      const code = (document.getElementById("cli-auth-code")?.value || "").trim();
      if (!code) { showToast(tr("toPasteCode")); return; }
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/profiles/${pid}/connections/${cid}/code`, {
          method: "POST",
          body: { code }
        });
        showToast(tr("toCodeSent"));
        const sent = e.target.querySelector?.('button[type="submit"]');
        if (sent) { sent.disabled = true; sent.textContent = tr("lyCheckingLogin"); }
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "profile-form") {
      e.preventDefault();
      const name = document.getElementById("pf-name").value.trim();
      const kind = document.getElementById("pf-kind").value;
      const origin = (document.getElementById("pf-origin").value || "").trim();
      const model = (document.getElementById("pf-model").value || "").trim();
      if (!name || !state.token || !state.orgId) { showToast(tr("toSignInFirst"), "info"); return; }
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("lySavingProfile"));
      try {
        const isCli = kind === "claude_cli" || kind === "codex_cli" || kind === "antigravity_cli";
        const consented = kind === "claude_cli" && Boolean(document.getElementById("pf-consent")?.checked);
        const needsConsent = kind === "claude_cli" && !consented;
        const created = await apiFetch(`/v1/orgs/${state.orgId}/profiles`, {
          method: "POST",
          body: { name, kind, subscription_opt_in: consented }
        });
        const profileId = created.data && created.data.profile ? created.data.profile.id : created.data.id;
        if (kind === "openai_endpoint" && profileId) {
          try {
            await apiFetch(`/v1/orgs/${state.orgId}/profiles/${profileId}/endpoint`, {
              method: "PUT",
              body: { origin, model, source: "local", api_key: null, api_key_opt_in: false, enabled: true, expected_revision: 0 }
            });
          } catch (err) {
            // The profile exists, so sending this form again would make a second one.
            closeModal(); showToast(`${tr("profileHalfSaved")}: ${errText(err)}`, "bad"); await refreshFromApi();
            return;
          }
        }
        closeModal(); showToast(needsConsent ? tr("claudeConsentLater") : `Profil "${name}" shranjen!`, needsConsent ? "info" : "ok");
        refreshFromApi();
        if (isCli && !needsConsent && profileId) {
          startCliLoginFlow(profileId);
        }
      } catch (err) { restore(); showToast(errText(err), "bad"); }
      return;
    }

    if (e.target.id === "endpoint-edit-form" && state.token && state.orgId) {
      e.preventDefault();
      const pid = e.target.getAttribute("data-profile-id");
      const rev = Number(e.target.getAttribute("data-rev") || 0);
      const origin = document.getElementById("ep-origin").value.trim();
      const model = document.getElementById("ep-model").value.trim();
      // The server replaces the whole configuration, so what the form does not show is sent back as it was.
      const saved = (state.profiles.find((p) => p.id === pid) || {}).endpoint || { source: "local", enabled: true, api_key_opt_in: false };
      const key = (document.getElementById("ep-key") || {}).value || null;
      if (saved.api_key_configured && !key) { showToast(tr("epKeyAgain"), "bad"); return; }
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/profiles/${pid}/endpoint`, {
          method: "PUT",
          body: { origin, model, source: saved.source, api_key: key, api_key_opt_in: saved.api_key_opt_in, enabled: saved.enabled, expected_revision: rev }
        });
        closeModal(); showToast(tr("toEndpointUpdated")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "dept-form" && state.token && state.orgId) {
      e.preventDefault();
      const name = document.getElementById("dp-name").value.trim();
      const description = document.getElementById("dp-desc").value.trim();
      const deskId = (document.getElementById("dp-desk") || {}).value || "";
      try {
        const created = await createOnce(e.target, [state.orgId, name, description], async (key) => {
          const res = await apiFetch(`/v1/orgs/${state.orgId}/departments`, {
            method: "POST", headers: { "Idempotency-Key": key }, body: { name, description }
          });
          if (!res.data || !res.data.id) return;
          state.selectedWorldNode = `dept:${res.data.id}`;
          if (deskId) {
            try {
              await apiFetch(`/v1/orgs/${state.orgId}/departments/${res.data.id}/sandbox-node`, {
                method: "PUT",
                body: { node_id: deskId }
              });
            } catch (err) {
              closeModal(); showToast(`${tr("deptHalfSaved")}: ${errText(err)}`, "bad"); await refreshFromApi();
              return;
            }
          }
        });
        if (!created) return;
        closeModal(); showToast(tr("toDeptCreated")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "dept-members-form" && state.token && state.orgId) {
      e.preventDefault();
      const did = e.target.getAttribute("data-dept-id");
      const rev = Number(e.target.getAttribute("data-dept-rev") || 0);
      const agents = Array.from(e.target.querySelectorAll('input[name="dept_agent"]:checked')).map((el) => el.value);
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/departments/${did}/members`, {
          method: "PUT",
          body: { agents, expected_revision: rev }
        });
        showToast(tr("toMembersSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "desktop-vm-form" && state.token && state.orgId) {
      e.preventDefault();
      const label = document.getElementById("vm-label").value.trim();
      const cpus = Number(document.getElementById("vm-cpus").value || 2);
      const memory_mb = Number(document.getElementById("vm-mem").value || 2048);
      const port = Number(document.getElementById("vm-port").value || 3001);
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("lyCreatingDesk"));
      try {
        showToast(tr("toDeskCreating", { label }), "info");
        await apiFetch(`/v1/orgs/${state.orgId}/desktop-containers`, {
          method: "POST",
          body: { label, cpus, memory_mb, port }
        });
        closeModal();
        showToast(tr("toDeskStarting", { label }), "ok");
        refreshFromApi();
      } catch (err) { restore(); showToast(errText(err), "bad"); }
      return;
    }

    if (e.target.id === "fresh-start-form" && state.token && state.orgId) {
      e.preventDefault();
      await submitFreshStart(e.target);
      return;
    }
    if (e.target.id === "plan-form" && state.token && state.orgId) {
      e.preventDefault();
      await submitPlan(e.target);
      return;
    }
    if (e.target.id === "trash-group-form" && state.token && state.orgId) {
      e.preventDefault();
      await submitTrashGroup(e.target);
      return;
    }
    if (e.target.id === "remove-agent-form" && state.token && state.orgId) {
      e.preventDefault();
      const agentId = e.target.getAttribute("data-agent-id");
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/remove`, { method: "POST", body: { confirm_name: e.target.querySelector('[name="confirm"]').value } });
        state.selectedWorldNode = "";
        closeModal(); showToast(tr("removeAgentDone"), "ok"); await refreshFromApi(); loadTrash();
      } catch (err) { showToast(errText(err), "bad"); }
      return;
    }

    if ((e.target.id === "agent-access-form" || e.target.id === "user-access-form") && state.token && state.orgId) {
      e.preventDefault();
      await submitAccessForm(e.target);
      return;
    }

    if (e.target.id === "machine-form" && state.token && state.orgId) {
      e.preventDefault();
      const label = document.getElementById("mc-label").value.trim();
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/remote-desktop/nodes`, {
          method: "POST",
          body: { label }
        });
        if (res.data && res.data.id) state.selectedWorldNode = `node:${res.data.id}`;
        closeModal(); showToast(tr("toMachineAdded")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "letta-create-form" && state.token && state.orgId) {
      e.preventDefault();
      const body = { name: document.getElementById("lt-name").value.trim(), base_url: document.getElementById("lt-url").value.trim() };
      const key = document.getElementById("lt-key").value;
      if (key) body.api_key = key;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/letta`, { method: "POST", body });
        showToast(tr("lettaAdded")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "letta-edit-form" && state.token && state.orgId) {
      e.preventDefault();
      const body = { name: document.getElementById("le-name").value.trim(), base_url: document.getElementById("le-url").value.trim() };
      const key = document.getElementById("le-key").value;
      const clear = document.getElementById("le-clear");
      if (key) body.api_key = key;
      else if (clear && clear.checked) body.clear_key = true;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/letta/${e.target.getAttribute("data-letta-id")}`, { method: "PUT", body });
        closeModal(); showToast(tr("lettaSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "letta-links-form" && state.token && state.orgId) {
      e.preventDefault();
      const server = e.target.getAttribute("data-letta-id");
      const wanted = new Map();
      e.target.querySelectorAll("select[data-letta-subject]").forEach((el) => wanted.set(`${el.getAttribute("data-letta-kind")}:${el.getAttribute("data-letta-subject")}`, el.value));
      try {
        // A subject's links are replaced as a whole, so only changed subjects are written and keep their other servers.
        for (const [key, access] of wanted) {
          const [kind, id] = key.split(":");
          const mine = state.letta.links.filter((l) => l.subject === kind && l.subject_id === id);
          const had = (mine.find((l) => l.server_id === server) || {}).access || "";
          if (had === access) continue;
          const links = mine.filter((l) => l.server_id !== server).map((l) => ({ server_id: l.server_id, access: l.access }));
          if (access) links.push({ server_id: server, access });
          await apiFetch(`/v1/orgs/${state.orgId}/letta/links/${kind}/${id}`, { method: "PUT", body: { links } });
        }
        closeModal(); showToast(tr("lettaLinksSaved"));
      } catch (err) { showToast(errText(err)); }
      await refreshFromApi();
      return;
    }

    if (e.target.id === "plugin-create-form" && state.token && state.orgId) {
      e.preventDefault();
      const body = { name: document.getElementById("pl-name").value.trim(), provider: document.getElementById("pl-provider").value, source: document.getElementById("pl-source").value.trim(), note: document.getElementById("pl-note").value.trim() };
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/plugins`, { method: "POST", body });
        showToast(tr("pluginAdded")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "plugin-edit-form" && state.token && state.orgId) {
      e.preventDefault();
      const body = { name: document.getElementById("pe-name").value.trim(), provider: document.getElementById("pe-provider").value, source: document.getElementById("pe-source").value.trim(), note: document.getElementById("pe-note").value.trim(), enabled: document.getElementById("pe-enabled").checked };
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/plugins/${e.target.getAttribute("data-plugin-id")}`, { method: "PUT", body });
        closeModal(); showToast(tr("pluginSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "plugin-links-form" && state.token && state.orgId) {
      e.preventDefault();
      const plugin = e.target.getAttribute("data-plugin-id");
      try {
        // A subject's links are replaced as a whole, so only changed subjects are written and keep their other plugins.
        for (const el of e.target.querySelectorAll("input[data-plugin-subject]")) {
          const kind = el.getAttribute("data-plugin-kind");
          const id = el.getAttribute("data-plugin-subject");
          const mine = state.plugins.links.filter((l) => l.subject === kind && l.subject_id === id).map((l) => l.plugin_id);
          if (mine.includes(plugin) === el.checked) continue;
          const ids = mine.filter((x) => x !== plugin);
          if (el.checked) ids.push(plugin);
          await apiFetch(`/v1/orgs/${state.orgId}/plugins/links/${kind}/${id}`, { method: "PUT", body: { plugin_ids: ids } });
        }
        closeModal(); showToast(tr("pluginLinksSaved"));
      } catch (err) { showToast(errText(err)); }
      await refreshFromApi();
      return;
    }

    if (e.target.id === "vault-create-form" && state.token && state.orgId) {
      e.preventDefault();
      const name = document.getElementById("vf-name").value.trim();
      const path = document.getElementById("vf-path").value.trim() || null;
      const description = document.getElementById("vf-desc").value.trim();
      const access_mode = document.getElementById("vf-mode").value;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/vaults`, { method: "POST", body: { name, path, description, access_mode } });
        showToast(tr("toVaultCreated")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "vault-assign-form" && state.token && state.orgId) {
      e.preventDefault();
      const vid = e.target.getAttribute("data-vault-id");
      const access_mode = document.getElementById("va-mode").value;
      const assigned_agent_ids = Array.from(e.target.querySelectorAll('input[name="va-agents"]:checked')).map((el) => el.value);
      const assigned_department_ids = Array.from(e.target.querySelectorAll('input[name="va-depts"]:checked')).map((el) => el.value);
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/vaults/${vid}`, { method: "PUT", body: { access_mode, assigned_agent_ids, assigned_department_ids } });
        closeModal(); showToast(tr("toVaultAccessSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "obsidian-skill-form" && state.token && state.orgId) {
      e.preventDefault();
      const name = document.getElementById("os-name").value.trim() || tr("vtUniSkill");
      const fileInput = document.getElementById("os-file");
      let filename = "obsidian-skill.md";
      let content = document.getElementById("os-content").value.trim();
      try {
        if (fileInput && fileInput.files && fileInput.files[0]) {
          filename = fileInput.files[0].name;
          content = await fileInput.files[0].text();
        }
        if (!content) { showToast(tr("toSkillNeeded")); return; }
        await apiFetch(`/v1/orgs/${state.orgId}/vaults/universal-skill`, { method: "PUT", body: { name, filename, content } });
        showToast(tr("toSkillSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "catalog-create-form" && state.token && state.orgId) {
      e.preventDefault();
      const kind = document.getElementById("cat-kind").value;
      const name = document.getElementById("cat-name").value.trim();
      const description = document.getElementById("cat-desc").value.trim();
      const fileInput = document.getElementById("cat-file");
      let content = document.getElementById("cat-content").value.trim();
      try {
        if (fileInput && fileInput.files && fileInput.files[0]) {
          content = await fileInput.files[0].text();
        }
        if (!content) { showToast(tr("toPluginNeeded")); return; }
        await apiFetch(`/v1/orgs/${state.orgId}/catalog`, {
          method: "POST",
          body: { kind, name, description, content, created_by: state.userName || "admin" }
        });
        showToast(tr("toLibAdded")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "catalog-assign-form" && state.token && state.orgId) {
      e.preventDefault();
      const cid = e.target.getAttribute("data-catalog-id");
      const assigned_agent_ids = Array.from(e.target.querySelectorAll('input[name="ca-agents"]:checked')).map((el) => el.value);
      const assigned_department_ids = Array.from(e.target.querySelectorAll('input[name="ca-depts"]:checked')).map((el) => el.value);
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/catalog/${cid}`, { method: "PUT", body: { assigned_agent_ids, assigned_department_ids } });
        closeModal(); showToast(tr("toAssignSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "agent-resources-form" && state.token && state.orgId) {
      e.preventDefault();
      const agentId = e.target.getAttribute("data-agent-id");
      const checkedVaults = new Set(Array.from(e.target.querySelectorAll('input[name="ed-vaults"]:checked')).map((el) => el.value));
      const checkedCat = new Set(Array.from(e.target.querySelectorAll('input[name="ed-catalog"]:checked')).map((el) => el.value));
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("lzSaving"));
      try {
        const ops = [];
        for (const v of (state.vaultsState.vaults || [])) {
          const had = (v.assigned_agent_ids || []).includes(agentId);
          const want = checkedVaults.has(v.id);
          if (had !== want) {
            const next = want ? [...(v.assigned_agent_ids || []), agentId] : (v.assigned_agent_ids || []).filter((id) => id !== agentId);
            ops.push(apiFetch(`/v1/orgs/${state.orgId}/vaults/${v.id}`, { method: "PUT", body: { assigned_agent_ids: next } }));
          }
        }
        for (const it of (state.catalogItems || [])) {
          const had = (it.assigned_agent_ids || []).includes(agentId);
          const want = checkedCat.has(it.id);
          if (had !== want) {
            const next = want ? [...(it.assigned_agent_ids || []), agentId] : (it.assigned_agent_ids || []).filter((id) => id !== agentId);
            ops.push(apiFetch(`/v1/orgs/${state.orgId}/catalog/${it.id}`, { method: "PUT", body: { assigned_agent_ids: next } }));
          }
        }
        await Promise.all(ops);
        showToast(tr("toAgentVaultsUpdated"), "ok");
        refreshFromApi();
      } catch (err) { showToast(errText(err), "bad"); }
      finally { restore(); }
      return;
    }

    if (e.target.id === "agent-form" && state.token && state.orgId) {
      e.preventDefault();
      const name = document.getElementById("ag-name").value.trim();
      const description = (document.getElementById("ag-desc")?.value || "").trim();
      const profile_id = document.getElementById("ag-prof").value;
      const model = readModelPickerValue("ag");
      const effort = (document.getElementById("ag-effort") || {}).value || "medium";
      const deskId = (document.getElementById("ag-desk") || {}).value || "";
      const backupProfile = (document.getElementById("ag-bk-prof") || {}).value || "";
      const backupModel = backupProfile ? readModelPickerValue("ag-bk") : "";
      const selVaults = Array.from(e.target.querySelectorAll('input[name="ag-vaults"]:checked')).map((el) => el.value);
      const selCat = Array.from(e.target.querySelectorAll('input[name="ag-catalog"]:checked')).map((el) => el.value);
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("lyCreatingAgent"));
      if (e.target.dataset.submitting) return;
      e.target.dataset.submitting = "true";
      let createdAgentId = null;
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/agents`, { method: "POST", body: { name, profile_id } });
        const aid = res.data && res.data.id;
        createdAgentId = aid;
        if (aid) {
          const followUps = [
            apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/effort`, { method: "PUT", body: { effort, model, ...(backupProfile && backupModel ? { backup_models: { [backupProfile]: backupModel } } : {}) } })
          ];
          if (backupProfile && backupProfile !== profile_id) {
            followUps.push(apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/route`, { method: "PUT", body: routeBody(profile_id, [backupLink(backupProfile)], false, 0) }));
          }
          if (description) {
            followUps.push(
              apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/description`, {
                method: "PUT",
                body: { description, expected_revision: 0 }
              })
            );
          }
          if (deskId) {
            followUps.push(
              apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/sandbox-node`, {
                method: "PUT",
                body: { node_id: deskId }
              })
            );
          }
          for (const vid of selVaults) {
            const v = (state.vaultsState.vaults || []).find((x) => x.id === vid);
            if (v) {
              followUps.push(apiFetch(`/v1/orgs/${state.orgId}/vaults/${vid}`, {
                method: "PUT",
                body: { assigned_agent_ids: [...new Set([...(v.assigned_agent_ids || []), aid])] }
              }));
            }
          }
          for (const cid of selCat) {
            const it = (state.catalogItems || []).find((x) => x.id === cid);
            if (it) {
              followUps.push(apiFetch(`/v1/orgs/${state.orgId}/catalog/${cid}`, {
                method: "PUT",
                body: { assigned_agent_ids: [...new Set([...(it.assigned_agent_ids || []), aid])] }
              }));
            }
          }
          const results = await Promise.allSettled(followUps);
          if (results.some((result) => result.status === "rejected")) throw new Error(tr("agentSettingsIncomplete"));
          state.selectedWorldNode = `agent:${aid}`;
          state.agentEfforts[aid] = effort;
          if (model) state.agentModels[aid] = model;
        }
        closeModal();
        showToast(tr("toAgentCreated", { name }), "ok");
        refreshFromApi();
      } catch (err) {
        if (createdAgentId) {
          state.selectedWorldNode = `agent:${createdAgentId}`;
          state.view = "world";
          closeModal();
          await refreshFromApi();
        } else {
          delete e.target.dataset.submitting;
          restore();
        }
        showToast(errText(err), "bad");
      }
      return;
    }

    if (e.target.id === "proactivity-form" && state.token && state.orgId) {
      e.preventDefault();
      const agentId = e.target.getAttribute("data-agent-id");
      const level = document.getElementById("proact-level").value;
      const instructions = document.getElementById("proact-text").value;
      const consent = level !== "off" && document.getElementById("proact-consent").checked;
      // The server has no row to switch off.
      if (level === "off" && !(state.proactivity && state.proactivity[agentId])) { showToast(tr("proactAlreadyOff")); return; }
      if (level !== "off" && !consent) { showToast(tr("proactNeedConsent"), "bad"); return; }
      const bytes = new TextEncoder().encode(instructions).length;
      if (bytes > 8192) { showToast(tr("proactTooLong", { bytes }), "bad"); return; }
      const interval_seconds = Number(document.getElementById("proact-interval").value);
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("lzSaving"));
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/proactivity`, { method: "PUT", body: { level, instructions, interval_seconds, consent } });
        showToast(tr("proactSaved"), "ok");
        refreshFromApi();
      } catch (err) {
        showToast(errText(err), "bad");
      } finally {
        restore();
      }
      return;
    }

    if (e.target.id === "rebind-form" && state.token && state.orgId) {
      e.preventDefault();
      const agentId = e.target.getAttribute("data-agent-id");
      const descRev = Number(e.target.getAttribute("data-desc-rev") || 0);
      const description = (document.getElementById("rebind-desc")?.value || "").trim();
      const profile_id = document.getElementById("rebind-profile").value;
      const model = readModelPickerValue("rebind");
      const effort = (document.getElementById("rebind-effort") || {}).value || "medium";
      const curAgent = state.agents.find((a) => a.id === agentId);
      const restore = setButtonBusy(e.target.querySelector('button[type="submit"]'), tr("lzSaving"));
      try {
        // Changing the profile clears the route, so the backup queue is read first and carried over.
        // A failed read stops here, before anything has changed.
        const moved = !curAgent || curAgent.profileId !== profile_id;
        const routePath = `/v1/orgs/${state.orgId}/agents/${agentId}/route`;
        const before = moved ? (await apiFetch(routePath)).data : null;
        const queue = before && Array.isArray(before.links) ? before.links.slice(1) : [];
        if (moved) await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/profile`, { method: "POST", body: { profile_id } });
        try {
          await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/effort`, { method: "PUT", body: { effort, model } });
          if (!curAgent || (curAgent.description || "") !== description) {
            await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/description`, {
              method: "PUT",
              body: { description, expected_revision: descRev }
            });
          }
        } finally {
          if (queue.length) {
            const after = (await apiFetch(routePath)).data || {};
            await apiFetch(routePath, { method: "PUT", body: routeBody(profile_id, queue, Boolean(before.policy && before.policy.api_key_opt_in), after.revision || 0) });
          }
        }
        state.agentEfforts[agentId] = effort;
        if (model) state.agentModels[agentId] = model; else delete state.agentModels[agentId];
        const reconfirm = moved && state.proactivity && state.proactivity[agentId] && state.proactivity[agentId].enabled;
        showToast(tr(reconfirm ? "proactRebound" : "toAgentSettingsSaved"), "ok");
        refreshFromApi();
      } catch (err) {
        showToast(errText(err), "bad");
      } finally {
        restore();
      }
      return;
    }

    if (e.target.id === "task-form" && state.token && state.orgId) {
      e.preventDefault();
      const input = document.getElementById("tk-input").value.trim();
      const agent_id = document.getElementById("tk-agent").value || null;
      const approval = document.getElementById("tk-approval").checked;
      const body = { input, agent_id, approval, shared: false, deferrable: false };
      try {
        const sent = await createOnce(e.target, [state.orgId, body], (key) => apiFetch(`/v1/orgs/${state.orgId}/tasks`, {
          method: "POST", headers: { "Idempotency-Key": key }, body
        }));
        if (!sent) return;
        closeModal(); showToast(tr("toTaskSubmitted")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "charter-form" && state.token && state.orgId) {
      e.preventDefault();
      const purpose = document.getElementById("ch-purpose").value;
      const instructions = document.getElementById("ch-instr").value;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/charter`, {
          method: "PUT",
          body: { purpose, instructions, expected_revision: state.charter.revision || 0 }
        });
        showToast(tr("toCharterSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "room-msg-form" && state.token && state.orgId) {
      e.preventDefault();
      // The room the form was drawn for; the selection may since have moved to another one.
      const roomId = e.target.getAttribute("data-room-id");
      const inp = document.getElementById("room-msg-input");
      const content = (inp.value || "").trim();
      if (!roomId || !content) return;
      try {
        const sent = await createOnce(e.target, [state.orgId, roomId, content], (key) => apiFetch(`/v1/orgs/${state.orgId}/collaboration/rooms/${roomId}/messages`, {
          method: "POST", headers: { "Idempotency-Key": key }, body: { content }
        }));
        if (!sent) return;
        // Cleared only once the server has it; text typed in the meantime stays.
        const live = document.getElementById("room-msg-input");
        if (live && live.value.trim() === content) live.value = "";
        state.worldLoadedAt = 0;
        showToast(tr("toMessagePosted")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "limits-form" && state.token && state.orgId) {
      e.preventDefault();
      const rawLimit = document.getElementById("inp-lim-7d").value.trim();
      const weekly = rawLimit === "" ? null : Number(rawLimit);
      if (weekly !== null && (!Number.isSafeInteger(weekly) || weekly < 0)) return;
      const rev = (state.orgBudget && state.orgBudget.revision) || 0;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/budgets/organization`, {
          method: "PUT",
          body: { limit_tokens: weekly, expected_revision: rev }
        });
        showToast(tr("toBudgetSaved"));
        await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "agent-dash-form" && state.token && state.orgId) {
      e.preventDefault();
      const aid = e.target.getAttribute("data-agent-id");
      if (state.agentDashboardDoc.agentId !== aid) return;
      const title = document.getElementById("dash-title").value.trim() || "Custom Dashboard";
      const code = document.getElementById("dash-code").value;
      try {
        const res = await apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/dashboard`, {
          method: "PUT",
          body: { title, enabled: true, code }
        });
        if (state.agentDashboardLoadedFor === aid) state.agentDashboardDoc = Object.assign({}, res.data, { agentId: aid });
        showToast(tr("toDashSaved"));
        render();
      } catch (err) { showToast(errText(err)); }
      return;
    }

    if (e.target.id === "prefs-form" && state.token && state.orgId) {
      e.preventDefault();
      const preferred_language = document.getElementById("pref-lang").value;
      const response_detail = document.getElementById("pref-detail").value;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/preferences`, {
          method: "PUT",
          body: { preferred_language, response_detail, expected_revision: state.preferences.revision || 0 }
        });
        showToast(tr("toSettingsSaved")); await refreshFromApi();
      } catch (err) { showToast(errText(err)); }
    }
  });

  document.addEventListener("change", async (e) => {
    if (e.target && e.target.id === "main-chat-agent-switch") {
      state.mainChatAgentId = e.target.value;
      try { localStorage.setItem("botbook_main_agent_id", state.mainChatAgentId); } catch (_) {}
      const first = state.sessions.find((s) => s.agent_id === state.mainChatAgentId);
      state.activeSessionId = first ? first.id : null;
      await loadActiveSessionMessages();
      return;
    }
    if (e.target && e.target.id === "proact-level") {
      const level = e.target.value;
      if (level !== "off") {
        document.getElementById("proact-interval").value = String(PROACT_INTERVALS[level]);
        const text = document.getElementById("proact-text");
        if (isDefaultProactText(text.value)) text.value = tr(`proactDefault_${level}`);
      }
      syncProactivityFields();
      return;
    }
    if (e.target && e.target.id === "pf-kind") {
      const isEp = e.target.value === "openai_endpoint";
      const epFields = document.getElementById("pf-endpoint-fields");
      const cliNote = document.getElementById("pf-cli-note");
      if (epFields) epFields.style.display = isEp ? "" : "none";
      if (cliNote) cliNote.style.display = isEp ? "none" : "";
      const consentWrap = document.getElementById("pf-consent-wrap");
      if (consentWrap) consentWrap.style.display = e.target.value === "claude_cli" ? "flex" : "none";
      return;
    }
    if (e.target && e.target.id === "bk-add-profile") {
      if (state.fallbackEditor) state.fallbackEditor.adding = e.target.value;
      const wrap = document.getElementById("bk-add-model-wrap");
      if (wrap) wrap.innerHTML = renderModelPickerHtml("bk-add", e.target.value, "");
      return;
    }
    if (e.target && e.target.id === "ag-bk-prof") {
      const wrap = document.getElementById("ag-bk-model-wrap");
      if (wrap) wrap.innerHTML = e.target.value ? renderModelPickerHtml("ag-bk", e.target.value, "") : "";
      return;
    }
    if (e.target && e.target.id === "ag-prof") {
      const wrap = document.getElementById("ag-model-wrap");
      if (wrap) wrap.innerHTML = renderModelPickerHtml("ag", e.target.value, "");
      return;
    }
    if (e.target && e.target.id === "rebind-profile") {
      const wrap = document.getElementById("rebind-model-wrap");
      if (wrap) wrap.innerHTML = renderModelPickerHtml("rebind", e.target.value, "");
      return;
    }
    const modSel = e.target && e.target.closest ? e.target.closest("[data-model-select]") : null;
    if (modSel) {
      const prefix = modSel.getAttribute("data-model-select");
      const customInp = document.getElementById(`${prefix}-model-custom`);
      if (customInp) {
        const show = modSel.value === "__custom__";
        customInp.style.display = show ? "" : "none";
        if (show) customInp.focus();
      }
      return;
    }
    const webBox = e.target && e.target.closest ? e.target.closest("[data-agent-web]") : null;
    if (webBox && state.token && state.orgId) {
      const aid = webBox.getAttribute("data-agent-web");
      const web = webBox.checked;
      webBox.disabled = true;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/effort`, { method: "PUT", body: { web } });
        state.webOff = state.webOff.filter((id) => id !== aid).concat(web ? [] : [aid]);
        showToast(tr(web ? "toWebOn" : "toWebOff"), "ok");
        const pages = document.querySelector ? document.querySelector("[data-agent-web-fetch]") : null;
        if (pages) { pages.disabled = !web; pages.checked = web && (state.webFetchOn || []).includes(aid); }
      } catch (err) { webBox.checked = !web; showToast(errText(err), "bad"); }
      webBox.disabled = false;
      return;
    }
    const fetchBox = e.target && e.target.closest ? e.target.closest("[data-agent-web-fetch]") : null;
    if (fetchBox && state.token && state.orgId) {
      const aid = fetchBox.getAttribute("data-agent-web-fetch");
      const web_fetch = fetchBox.checked;
      fetchBox.disabled = true;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/effort`, { method: "PUT", body: { web_fetch } });
        state.webFetchOn = (state.webFetchOn || []).filter((id) => id !== aid).concat(web_fetch ? [aid] : []);
        showToast(tr(web_fetch ? "toWebFetchOn" : "toWebFetchOff"), "ok");
      } catch (err) { fetchBox.checked = !web_fetch; showToast(errText(err), "bad"); }
      fetchBox.disabled = false;
      return;
    }
    const effSel = e.target && e.target.closest ? e.target.closest("[data-inline-effort]") : null;
    if (effSel && state.token && state.orgId) {
      const aid = effSel.getAttribute("data-inline-effort");
      const effort = effSel.value;
      try {
        await apiFetch(`/v1/orgs/${state.orgId}/agents/${aid}/effort`, { method: "PUT", body: { effort } });
        state.agentEfforts[aid] = effort;
        showToast(tr("toEffortSet", { effort }), "ok");
      } catch (err) { showToast(errText(err), "bad"); }
      return;
    }
  });

  // Auto-grow chat textarea (no scrollbar until 220px) + Enter to send / Shift+Enter for newline
  document.addEventListener("input", (e) => {
    if (e.target && e.target.hasAttribute && e.target.hasAttribute("data-code-search")) {
      const q = e.target.value.trim().toLowerCase();
      document.querySelectorAll(".code-project[data-search]").forEach((row) => { row.hidden = Boolean(q) && !row.getAttribute("data-search").includes(q); });
      return;
    }
    if (state.design && e.target && e.target.id === "design-time") {
      showStage(Number(e.target.value), false);
      document.getElementById("design-clock").textContent = `${Number(e.target.value).toFixed(2)} s`;
      return;
    }
    if (state.design && e.target && e.target.id === "design-layer") { state.design.layer = Number(e.target.value); showStage(state.design.time, false); return; }
    const codingInput = e.target && e.target.getAttribute && e.target.getAttribute("data-coding");
    if (codingInput) {
      const stale = Boolean(state.codingScript);
      setCodingField(codingInput, e.target.type === "checkbox" ? e.target.checked : e.target.value);
      // The custom model field appears only when it is chosen.
      if (codingInput === "draft.model" || stale) render();
      return;
    }
    if (e.target && e.target.id === "chat-input") {
      if (e.target.dataset.draftKey) state.chatDrafts[e.target.dataset.draftKey] = e.target.value;
      e.target.style.height = "auto";
      const h = Math.min(e.target.scrollHeight, 220);
      e.target.style.height = `${h}px`;
      e.target.style.overflowY = e.target.scrollHeight > 220 ? "auto" : "hidden";
    }
  });
  document.addEventListener("keydown", (e) => {
    if (e.target && e.target.id === "chat-input" && e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      const form = e.target.closest("form");
      if (form) form.requestSubmit();
    }
  });

  document.addEventListener("keydown", (e) => {
    const root = document.getElementById("modal-root");
    if (e.key !== "Escape" || e.isComposing || !root || root.hidden !== false || root.sticky) return;
    e.preventDefault();
    stopCliLoginPoll();
    closeModal();
  });
  document.addEventListener("keydown", designArrows);
  document.addEventListener("pointerdown", designDragStart);
  document.addEventListener("pointermove", designDragMove);
  document.addEventListener("pointerup", designDragEnd);
  document.addEventListener("pointercancel", designDragEnd);

  // Interactive pan & wheel-zoom on Svet canvas
  let dragState = null;
  let cardDrag = null;
  let cardDragged = false;
  function redrawWorldLayer() {
    if (!cardDrag) return;
    cardDrag.frame = 0;
    const layer = document.getElementById("world-pan-layer");
    if (!layer) return;
    const layout = worldLayout();
    layer.style.width = `${layout.width}px`;
    layer.style.height = `${layout.height}px`;
    layer.innerHTML = worldLayerHtml(layout, state.selectedWorldNode || "");
  }
  // Two fingers on the canvas zoom around the point between them.
  const touches = new Map();
  let pinch = null;
  const spread = () => {
    const [a, b] = [...touches.values()];
    return { distance: Math.hypot(a.x - b.x, a.y - b.y) || 1, x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  };
  document.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "touch" && e.target.closest("#world-viewport")) {
      if (e.isPrimary) touches.clear();
      touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (touches.size === 2) {
        cardDrag = null;
        dragState = null;
        cardDragged = true;
        pinch = spread();
        return;
      }
    }
    cardDragged = false;
    const card = e.target.closest("#world-viewport [data-drag]");
    if (card && e.button === 0) {
      const key = card.getAttribute("data-drag");
      cardDrag = { key, x: e.clientX, y: e.clientY, base: worldPositions()[key] || { dx: 0, dy: 0 }, left: card.offsetLeft || 0, top: card.offsetTop || 0, moved: false, frame: 0 };
      return;
    }
    const vp = e.target.closest("#world-viewport");
    if (!vp || e.target.closest("button, input, select, .world-zoom-bar")) return;
    dragState = { x: e.clientX - state.worldPanX, y: e.clientY - state.worldPanY, vp };
    vp.classList.add("dragging");
  });
  document.addEventListener("pointermove", (e) => {
    if (touches.has(e.pointerId)) touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinch && touches.size === 2) {
      const now = spread();
      state.worldPanX += now.x - pinch.x;
      state.worldPanY += now.y - pinch.y;
      zoomWorld(state.worldZoom * now.distance / pinch.distance, now.x, now.y);
      pinch = now;
      return;
    }
    if (cardDrag) {
      const dx = (e.clientX - cardDrag.x) / state.worldZoom;
      const dy = (e.clientY - cardDrag.y) / state.worldZoom;
      if (!cardDrag.moved && Math.hypot(dx, dy) < 5) return;
      cardDrag.moved = true;
      // A card stops at the top and left edge instead of storing a distance it cannot show.
      worldPositions()[cardDrag.key] = {
        dx: Math.round(cardDrag.base.dx + Math.max(dx, 16 - cardDrag.left)),
        dy: Math.round(cardDrag.base.dy + Math.max(dy, 40 - cardDrag.top))
      };
      if (!cardDrag.frame) {
        const frame = window.requestAnimationFrame || ((fn) => setTimeout(fn, 16));
        cardDrag.frame = frame(redrawWorldLayer) || 1;
      }
      return;
    }
    if (!dragState) return;
    state.worldPanX = e.clientX - dragState.x;
    state.worldPanY = e.clientY - dragState.y;
    applyWorldTransform();
  });
  function endDrag(e) {
    if (e && touches.delete(e.pointerId) && pinch) {
      if (touches.size < 2) pinch = null;
      return;
    }
    if (cardDrag) {
      if (cardDrag.moved) { cardDragged = true; saveWorldPositions(); render(); }
      cardDrag = null;
    }
    if (dragState) { dragState.vp.classList.remove("dragging"); dragState = null; }
  }
  document.addEventListener("pointerup", endDrag);
  document.addEventListener("pointercancel", endDrag);
  document.addEventListener("wheel", (e) => {
    if (!e.target.closest("#world-viewport")) return;
    e.preventDefault();
    // Trackpads send many small steps and mouse wheels few large ones; both follow the distance.
    const distance = Math.max(-120, Math.min(120, e.deltaY * (e.deltaMode === 1 ? 16 : 1)));
    zoomWorld(state.worldZoom * Math.exp(-distance * 0.0016), e.clientX, e.clientY);
  }, { passive: false });
  window.addEventListener("message", dashboardMessage);

  // Restore persisted session before first render so page refresh never forces re-login
  document.documentElement.lang = state.lang;
  const hadSavedSession = restoreSession();
  apiFetch("/v1/setup/status").then((res) => {
    if (res.data && typeof res.data.initialized === "boolean") {
      state.setupInitialized = res.data.initialized;
      if (!state.setupInitialized && state.token) {
        clearSession();
      }
      syncLoginScreen();
    }
  }).catch(() => {});

  if (hadSavedSession) {
    refreshFromApi().then(() => {
      if (state.token) startSse();
    }).catch(() => {
      clearSession();
      render();
    });
  }

  render();
})();
