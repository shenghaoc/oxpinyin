# Sentence surface

Status: **reference**, machine-read.

This file declares the sentence-selection residual: the inputs where oxpinyin's n-best sentences differ from the pin's under the maintainer's rulings.
`tests/common/sentence_fixture.rs` reads the residual table below.
The sentence decoder is described in [conversion](../design/conversion.md#sentence-decoding), and the rulings S1, S2 and S3 in the [algorithm-precondition rule](compatibility-policy.md#algorithm-precondition-violations).

## Selection residuals

The gate compares each comparable input of `fixtures/w4/oracle-sentence-surface.txt` at three strictnesses (the 7 junk-leading inputs that the pin cannot parse are excluded):

- **1-best:** `pinyin_get_sentence(0)` is equal.
- **n-best distinct set:** the set of decoded sentences is equal, ignoring order and duplicates.
- **n-best ordered list:** the ordered sentences are equal. The first six candidate rows move with them, because the rows are those sentences prepended.

The 500-row gate figures are in the [parity numbers](../runbooks/goldens-and-pins.md#2-the-frozen-parity-numbers).
The supplementary fixture `fixtures/w4/oracle-sentence-tie-order.txt` has 62 pin-equal inputs and 156 exact ruled selection residuals.
The residual is hypothesis selection, not display order: the two sides keep different survivors in the top 3.
The residual does not reach the candidate surface: the frozen candidate capture matches the pin on every row ([parity numbers](../runbooks/goldens-and-pins.md#2-the-frozen-parity-numbers)).

The gate is the test module `sentence_surface_parity` (`src/editor/runtime/tests.rs`), which calls `sentence_tail::measure` over the pinned data package.
It checks guessed status, the whole indexed list and all six candidate rows of every input against the pin, or against the input's declared residual, before it checks the counts, so a fixed residual and a new regression cannot cancel.
`tests/fixtures/sentence-surface/residuals.txt` binds the nine complete subject observations of the 500-row gate.

**Ruling (maintainer): a permanent divergence.**
The pin selects on `gfloat m_poss`, accumulated with a natural `log` per step and compared by exact float through the node store, the beam and the tails; the tail sort truncates differences below 1.0 to a tie (`phonetic_lookup.h:66-91`, `:174-178`, `:663`, `:692`).
Matching it needs the same `gfloat` values, which needs a platform `log` with no cross-platform bit-exactness guarantee. Constitution item 6 requires output to be a function of (input, user state, options) on every OS.
So the counts are a recorded constant, not a target of zero, and row 11 of the compatibility policy carries the classification.
The ruling reopens only on a pin change that accepts platform-locked floating point, or on a leak of the residual onto the candidate surface.

### #1378 current sentence-selection residuals

Each input below differs from the pin and passes only against its complete subject surface in `oracle-sentence-tie-order.txt`, POLICY-ACCEPTED under the S1/S2/S3 repairs.
The selection residuals are not attributed to libm.

| Input | Disposition |
| --- | --- |
| `diu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `ri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `seng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `pingshuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `baori` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `lianting` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `jiangtuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `ponuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `jiadiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `qiaxian` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `gediu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `chuanseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shuanxiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `miaori` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `foudiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `jiangseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `heiri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `luanseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `dianzhuang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `binri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zangdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `pengnuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `naidiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `rengnuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `rangdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `daizuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `potuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `maidiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `wairi` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `raori` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xieaituan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `geizuiri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tuanbeiseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `niuanshuannuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `baobangshuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zeniangsongdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `songhaituan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `yingzuanzhou` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xiongkenxiongtuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xinzuiliuzuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `yuqiamenuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `jiangniemanuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xikabendiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `kuishakuangdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zashuanpaqing` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tapikaori` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `kaliantai` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `liaoqianuo` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `qianzhaokongceng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `senyangtuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shehecairi` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `juedaozuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xuanshuanpaoshan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zengongdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zangnanuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tuangeidong` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tetianyun` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `chongfangzongdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shuanfousha` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `bangzhuaishuailozengbeilandiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `junshuiyunxianshoukuanshangniukeniu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `kuogaishaoniangtuanfu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `popashangqianguokuazhushuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `dianchangyoutengkuangliaocituan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `saibiaoshuanxingmudun` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `touzhuoguarennengailuchouyangkuidiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `nuanzuanduiguafa` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `funuanchaneiwudingoukuaipingceng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `caidunshaosongleisibaoruanxuanzuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `hunbiankuafengzanxiahangshuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `baishuangjianluzhuwawuwoyaoqinri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `futaixieliangseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zhinaikaoniaozhengshuanlengerchangseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shuangmiaozuanqingtawolaocucaogou` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `biraoguofenshenshuangxianrun` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tianchushugubanzunhahanyeshuangtuanfu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `qunruihuoshuisongchonggaohuainaoounvenuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tunshicehongshuanxiangxingmeng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `dupanggentuanming` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `difolandaochediu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `chanshuanguadiebaizezarengwangguigui` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `liekuairichazeng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `wujuebeiminchenshuanzonghao` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `cicangcuohuangheizahuangaiguodiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `mangmiaoerkaosawangliaomiunglengbieyu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `chuaiernaoshuansheguitao` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `benchehaishuannuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `diancuchuaijuanyuancui` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zhuainukuaitiluo` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zaicuituanshidie` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `junsantuoliaolan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `guanwaimushuanbenfanraokang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `naduanriyannuanshoushuanshenzhouruisong` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `quanqiongbingaoreayuanfengshuanzetian` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `ranjieruipaodiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `paipieshunmouruogengaineshaihuannuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `maiduandouhadiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tanggoutaoshuandiukuanniecailanseque` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `liaonipuluosang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `huanlingaojingkuncadiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `geiersichanshuandengruandanglangduoheian` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `paojuanmangaopadianzhaicenggehunguaimei` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `paimanqusengkasiqieguanchaihuichawa` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zhi'maofeng'reze'lun'lianzhuang'bin` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `qian'ce'tai'pan'han'yuanshuan'shunguai'tiechen` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tunen'shang'zaoyu'souzen'liecai'couling'ruhuan'diu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `fojin'haotie` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `pan'chuangga'xue'leng'katuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `menxia'sunchou'men'shuan'wan'bi'shuo'rao` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `qinglei'rengning'bu'shuan'li'maohuai'diaozou'er` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `sanxia'fang'chidiao'dai'taihuang'shun'youbing'pengdiu` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `rongkan'mu'nenlin'duo'zen'xiucou'pian'chuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zi'weng'pendian` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `pan'lian'a` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `peiku'tuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `jianshai'hengwai'sun'xianzui'rongnve'nurui'liaoka` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `ruo'cuo'hao'gunnuan'tao'tuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `fankai'ng'lieduan'se'kengri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `hun'liao'zou'chuogang'cengtuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `suiman'zhi'lengtuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zha'shuo'he'luoao'chanzuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `ruanxun'shu'oulao'shuan'wangshuan'sengruo'tiao` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `pao'nenfou'shuannu'yuken` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `ga'yao'kongo'pa'longri` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `chou'mieshuan'pinpie'gengchang'jiang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `fenbiao'jie'lang'pinxun'neinuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `fen'wo'hun'huochui'saoting'jile'gui'zuanbo` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shuangluanheixion` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `luantia` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `huikangyuantia` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `goug` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `banrengou'gon` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tunshuanzengch` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tuanduanluanra` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `luotuanquans` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `leichel` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `piaonuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `piaotuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `bieyuemian` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shengseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `gangnuochuangnuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `piexiannuochang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `yangdianlingduan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `dangshuandie` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `zuoqiebang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xuanshuanhang` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `nvetiantuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `diajiongjuantuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `xingshuan` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `piaomiequanseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `kuangshuansao` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `hengshuaiseng` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `tingshuanduanhuo` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `seng)` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |
| `shenzuanjiao%` | POLICY-ACCEPTED, unchanged S1/S2/S3 selection |

### 500-input reconciliation

The 500-input gate has nine complete ordered-list differences: four first differ at rank 0, three at rank 1 and two at rank 2.
None is a permutation; `rongkan…` changes duplicate multiplicity and keeps the distinct set.
Each is POLICY-ACCEPTED under an existing selection ruling.
The 500-input fixture reads only through the last surviving n-best candidate's index, so the final repeated row of `qinglei…` (both sides) and of `rongkan…` (subject) is not read here.

| Input | Pin ordered sentences | Subject ordered sentences | Covering record |
| --- | --- | --- | --- |
| `fupie` | 副撇 → 副瞥 → 副暼 | 副撇 → 副瞥 → 副氕 | S2 earlier batch tie |
| `liangmudianse` | 两亩点色 → 两亩电色 → 两亩点瑟 | 两亩点色 → 两目的安瑟 → 两亩电色 | S1/S2 node admission, then S3 |
| `xinzuiliuzuan` | 新最刘钻 → 新最刘纂 → 新最刘赚 | 新最刘钻 → 新最刘纂 → 新最六祖庵 | #1378 exact S1/S2/S3 entry |
| `zashuanpaqing` | 杂拴帕清 → 杂拴帕请 → 杂拴帕情 | 杂树安帕清 → 杂树安帕请 → 杂树安帕情 | #1378 exact S1/S2/S3 entry |
| `tunshicehongshuanxiangxingmeng` | 吞噬册红拴象形梦 → 吞噬册红拴向星盟 → 吞噬册红拴象形蒙 | 吞噬册红薯安详星梦 → 吞噬册红薯安详星盟 → 吞噬册红薯安详幸蒙 | #1378 exact S1/S2/S3 entry |
| `dupanggentuanming` | 度旁根团名 → 度旁根团名 → 度旁根团明 | 度旁根团名 → 度旁根团明 → 度旁根湍鸣 | #1378 exact S1/S2/S3 entry |
| `junsantuoliaolan` | 军三托蓼兰 → 军三托蓼蓝 → 军三脱了兰 | 军三托里奥兰 → 军三托里奥蓝 → 军三托里奥栏 | #1378 exact S1/S2/S3 entry |
| `qinglei'rengning'bu'shuan'li'maohuai'diaozou'er` | 清泪仍宁不拴礼貌淮调走而 → 清泪仍宁不拴礼貌淮调走二 | 清泪仍宁部署案例毛淮调走而 → 清泪仍宁部署案例毛淮调走二 | #1378 exact S1/S2/S3 entry |
| `rongkan'mu'nenlin'duo'zen'xiucou'pian'chuan` | 容看亩嫩林多怎修凑片传 → 容看亩嫩林多怎修凑片传 → 容看亩嫩林多怎修凑篇串 | 容看亩嫩林多怎修凑片传 → 容看亩嫩林多怎修凑篇串 | #1378 exact S1/S2/S3 entry |

On the `phrases` profile (tkrzw, the pinyin facade, options `0x18a`, sort word `0x1e`), two further inputs differ in the third n-best sentence.
They are POLICY-ACCEPTED under S2: the tied members have equal scores, and oxpinyin takes the earlier batch position where the pin takes libstdc++'s order among equal heap elements.
The fresh-profile fixtures do not hold them.

| Input | Pin ordered sentences | Subject ordered sentences | Covering record |
| --- | --- | --- | --- |
| `neng` | 能 → 能 → 䏻 | 能 → 能 → 㴰 | S2 earlier batch tie |
| `nou` | 耨 → 耨 → 鐞 | 耨 → 耨 → 鎒 | S2 earlier batch tie |
