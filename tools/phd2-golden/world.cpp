// SkyCtl's lockstep world for PHD2's algorithms (MIT, SkyCtl's own code). Plan section 4.3, PR 1.4.
//
// A pixel-space mount model, the same in C++ (here) and in Rust (crates/tracking/tests/phd2_closed_loop.rs):
// every frame the error of each axis is  disturbance + noise + position  (the position is what the guide pulses
// have moved), an algorithm turns it into a move, the output stage turns the move into whole milliseconds
// (PHD2's floor(|x| / rate + 0.5), capped), and the pulse moves the position through a dead band.
// Only + - * / and floor are used, so both sides agree to the last bit; the values are printed as raw bits.
//
//   phd2-world <identity|phd2> < scenario.txt > trace.txt
//
// The scenario file is written by the Rust test (it carries every disturbance and noise value, so no random
// generator has to agree between the languages). Lines:
//   WORLD east=1 south=1 lash_ra=0 lash_dec=0 stiction=0 sign_ra=1 sign_dec=1 maxms=2500
//   F d_ra n_ra d_dec n_dec      one frame          DROP   a frame with no measurement (no step, no pulse)
//   RESET                        both algorithms reset       FLIP ra|dec|both   the pulses' effect reverses
// `identity` runs PHD2's Identity algorithm on both axes; `phd2` runs Hysteresis on RA and Resist Switch on Dec,
// with the parameters the old guider uses today (aggression 0.7, min move 0.15, hysteresis 0.1, fast switch on).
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

struct AxisWorld
{
    Algo al;
    double p = 0, q = 0, sign = 1, neg = 1, lash = 0;
    void frame(double e, long maxms, long stiction, double *outMove, long *signedMs, double *in)
    {
        *in = e;
        double out = al.a->result(e);
        *outMove = out;
        long ms = (long) floor(fabs(out) / RATE + 0.5);
        if (ms > maxms) ms = maxms;
        if (ms < stiction) ms = 0;
        double s = out > 0 ? 1.0 : -1.0;
        *signedMs = out > 0 ? ms : -ms;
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
    if (cfg == "identity") { ra.al.make("identity"); dec.al.make("identity"); }
    else
    {
        ra.al.make("hysteresis");
        for (const char *kv : { "minMove=0.15", "hysteresis=0.1", "aggression=0.7" }) ra.al.set(kv);
        dec.al.make("resistswitch");
        for (const char *kv : { "minMove=0.15", "aggression=0.7", "fastSwitch=1" }) dec.al.set(kv);
    }
    long maxms = 2500, stiction = 0;
    std::string line;
    long t = 0;
    Debug.capture = false;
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
                else if (k == "maxms") maxms = (long) v;
            }
        }
        else if (line == "RESET") { ra.al.a->reset(); dec.al.a->reset(); printf("RESET\n"); }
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
            double ri, di, ro, dO; long rm, dm;
            ra.frame(d1 + n1 + ra.p, maxms, stiction, &ro, &rm, &ri);
            dec.frame(d2 + n2 + dec.p, maxms, stiction, &dO, &dm, &di);
            printf("%ld,%s,%s,%ld,%s,%s,%ld\n", t++, bits(ri).c_str(), bits(ro).c_str(), rm, bits(di).c_str(), bits(dO).c_str(), dm);
        }
    }
    return 0;
}
