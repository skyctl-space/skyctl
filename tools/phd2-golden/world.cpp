// SkyCtl's lockstep world for PHD2's algorithms (MIT, SkyCtl's own code). Plan section 4.3, PR 1.4.
//
// A pixel-space mount model, the same in C++ (here) and in Rust (crates/tracking/tests/phd2_closed_loop.rs):
// every frame the error of each axis is  disturbance + noise + position  (the position is what the guide pulses
// have moved), an algorithm turns it into a move, the output stage turns the move into whole milliseconds
// (PHD2's own output stage: floor(|x| / rate + 0.5), capped per axis), and the pulse moves the position through a dead band.
// Only + - * / and floor are used, so both sides agree to the last bit; the values are printed as raw bits.
//
//   phd2-world <identity|phd2|lowpass|lowpass2|zfilter> < scenario.txt > trace.txt
//
// The scenario file is written by the Rust test (it carries every disturbance and noise value, so no random
// generator has to agree between the languages). Lines:
//   WORLD east=1 south=1 lash_ra=0 lash_dec=0 stiction=0 sign_ra=1 sign_dec=1 maxms=2500
//   F d_ra n_ra d_dec n_dec      one frame          DROP   a frame with no measurement (no step, no pulse)
//   RESET                        both algorithms reset       FLIP ra|dec|both   the pulses' effect reverses
// `identity` runs PHD2's Identity algorithm on both axes; `phd2` runs Hysteresis on RA and Resist Switch on Dec,
// with the parameters the old guider uses today (aggression 0.7, min move 0.15, hysteresis 0.1, fast switch on).
// `lowpass`, `lowpass2` and `zfilter` (stages 2.2 and 2.3) run that algorithm on both axes (min move 0.15, slope weight 5 / aggressiveness 80 / exposure factor 2).
#define main harness_main
#include "harness.cpp"
#undef main

static const double RATE = 1.0 / 1024.0; // px per millisecond, a power of two: every position is exact

static std::string bits(double v)
{
    uint64_t u;
    memcpy(&u, &v, sizeof u);
    char b[20];
    snprintf(b, sizeof b, "%016llx", (unsigned long long) u);
    return b;
}

// The mount's side of one axis: where the pulses have moved the star (`p`), through a dead band.
struct AxisWorld
{
    double p = 0, q = 0, sign = 1, neg = 1, lash = 0;
    // `ms` is what PHD2's output stage decided (signed like the move, not the direction letter); `s` the sign of the move.
    void pulse(double s, long ms, long stiction)
    {
        if (ms < stiction) ms = 0; // a mount that ignores a short pulse: PHD2 still sent it, it moves nothing
        double px = (double) ms * RATE * (s > 0 ? 1.0 : neg);
        q += -s * px * sign;
        double h = lash / 2.0;
        if (q - p > h) p = q - h; else if (p - q > h) p = q + h;
    }
};

int main(int argc, char **argv)
{
    std::string cfg = argc > 1 ? argv[1] : "phd2";
    AxisWorld ra, dec;
    // PHD2's own output stage (Mount::MoveOffset and Scope::MoveAxis, verbatim extracts): a mount offset is given, so no trigonometry is
    // involved; the calibration rate is RATE on both axes, the caps are `maxms`.
    TestScope sc;
    Calibration c;
    c.xAngle = 0; c.yAngle = 1.5707963267948966; c.xRate = RATE; c.yRate = RATE; c.isValid = true;
    set_cal(sc, c);
    sc.canPulseGuide = true;
    sc.DeferPulseLimitAlertCheck();
    std::unique_ptr<GuideAlgorithm> raAlgo, decAlgo;
    if (cfg == "identity") { raAlgo.reset(make_algo("identity", GUIDE_RA, &sc)); decAlgo.reset(make_algo("identity", GUIDE_DEC, &sc)); }
    else if (cfg == "lowpass" || cfg == "lowpass2" || cfg == "zfilter")
    {
        const char *second = cfg == "lowpass" ? "slopeWeight=5" : cfg == "lowpass2" ? "aggressiveness=80" : "expFactor=2";
        raAlgo.reset(make_algo(cfg, GUIDE_RA, &sc));
        decAlgo.reset(make_algo(cfg, GUIDE_DEC, &sc));
        for (const char *kv : { "minMove=0.15", second })
            for (GuideAlgorithm *a : { raAlgo.get(), decAlgo.get() }) { std::string k(kv); size_t e = k.find('='); a->SetParam(k.substr(0, e), atof(kv + e + 1)); }
    }
    else
    {
        raAlgo.reset(make_algo("hysteresis", GUIDE_RA, &sc));
        for (const char *kv : { "minMove=0.15", "hysteresis=0.1", "aggression=0.7" }) { std::string k(kv); size_t e = k.find('='); raAlgo->SetParam(k.substr(0, e), atof(kv + e + 1)); }
        decAlgo.reset(make_algo("resistswitch", GUIDE_DEC, &sc));
        for (const char *kv : { "minMove=0.15", "aggression=0.7", "fastSwitch=1" }) { std::string k(kv); size_t e = k.find('='); decAlgo->SetParam(k.substr(0, e), atof(kv + e + 1)); }
    }
    sc.m_pXGuideAlgorithm = raAlgo.get();
    sc.m_pYGuideAlgorithm = decAlgo.get();
    sc.m_maxRaDuration = 2500; sc.m_maxDecDuration = 2500;
    long stiction = 0;
    std::string line;
    long t = 0;
    Debug.capture = false;
    g_shim_now = 1000000L;
    while (std::getline(std::cin, line))
    {
        if (line.empty() || line[0] == '#') continue;
        if (line.compare(0, 6, "WORLD ") == 0)
        {
            std::istringstream ss(line.substr(6));
            std::string kv;
            while (ss >> kv)
            {
                size_t e = kv.find('=');
                std::string k = kv.substr(0, e);
                double v = atof(kv.c_str() + e + 1);
                if (k == "east") ra.neg = v;
                else if (k == "south") dec.neg = v;
                else if (k == "lash_ra") ra.lash = v;
                else if (k == "lash_dec") dec.lash = v;
                else if (k == "stiction") stiction = (long) v;
                else if (k == "sign_ra") ra.sign = v;
                else if (k == "sign_dec") dec.sign = v;
                else if (k == "maxms") { sc.m_maxRaDuration = (int) v; sc.m_maxDecDuration = (int) v; }
            }
        }
        else if (line == "RESET") { raAlgo->reset(); decAlgo->reset(); printf("RESET\n"); }
        else if (line.compare(0, 5, "FLIP ") == 0)
        {
            std::string w = line.substr(5);
            if (w == "ra" || w == "both") ra.sign = -ra.sign;
            if (w == "dec" || w == "both") dec.sign = -dec.sign;
            printf("FLIP %s\n", w.c_str());
        }
        else if (line == "DROP") { printf("%ld,DROP\n", t++); }
        else if (line.compare(0, 2, "F ") == 0)
        {
            double d1, n1, d2, n2;
            sscanf(line.c_str() + 2, "%lf %lf %lf %lf", &d1, &n1, &d2, &n2);
            double ei = d1 + n1 + ra.p, ej = d2 + n2 + dec.p;
            GuiderOffset ofs;
            ofs.cameraOfs = PHD_Point(0, 0);
            ofs.mountOfs = PHD_Point(ei, ej);
            sc.calls.clear();
            pFrame->alerts.clear();
            pFrame->m_frameCounter = (int) t + 1;
            sc.m_lastStep.frameNumber = -1;
            g_shim_now += 1;
            sc.MoveOffset(&ofs, MOVEOPTS_GUIDE_STEP);
            const GuideStepInfo& i = sc.m_lastStep;
            double ro = 0, dO = 0; long rm = 0, dm = 0;
            if (i.frameNumber >= 0)
            {
                ro = i.guideDistanceRA; dO = i.guideDistanceDec;
                rm = ro > 0 ? i.durationRA : -i.durationRA;
                dm = dO > 0 ? i.durationDec : -i.durationDec;
            }
            ra.pulse(ro > 0 ? 1.0 : -1.0, labs(rm), stiction);
            dec.pulse(dO > 0 ? 1.0 : -1.0, labs(dm), stiction);
            printf("%ld,%s,%s,%ld,%s,%s,%ld\n", t++, bits(ei).c_str(), bits(ro).c_str(), rm, bits(ej).c_str(), bits(dO).c_str(), dm);
        }
    }
    return 0;
}
