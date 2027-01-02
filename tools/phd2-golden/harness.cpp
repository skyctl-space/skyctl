// SkyCtl's golden-vector harness for PHD2 (MIT, SkyCtl's own code).
// It drives PHD2's own guide-algorithm code (compiled whole and unmodified against shim/phd.h) and
// a few verbatim extracts, and prints PHD2's numbers. See README.md.
//
//   phd2-golden gen <outdir>     every vector: digests, heads, boundary files, extract vectors
//   phd2-golden run              one scenario from stdin, one line per input on stdout
//
// Scenario text for `run`:  ALGO <name> | SET k=v [k=v ...] | RESET | IN <x>  (a bare number is an input)
#include <algorithm>
#include <cassert>
#include <cmath>
#include <complex>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <fstream>
#include <iostream>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#include <sys/stat.h>
#include <vector>
// The algorithms keep their state in private members; a test harness reads it (layout is unchanged).
#define private public
#define class struct
#define protected public
#include "phd.h"
#undef class
#undef private
#undef protected

DebugLog Debug;
ConfigStub *pConfig = new ConfigStub();
FrameStub *pFrame = new FrameStub();
CameraStub *pCamera = new CameraStub();
wxPoint wxDefaultPosition;

// ---- the verbatim extracts ----
struct DitherSpiral
{
    int x, y, dx, dy;
    bool prevRaOnly;
    DitherSpiral() { Reset(); }
    void Reset();
    void GetDither(double amount, bool raOnly, double *dRA, double *dDec);
};
struct CalstepDialog
{
    enum { DEFAULT_STEPS = 12, DEFAULT_DISTANCE = 25 };
    static int GetCalibrationDistance(int focalLength, double pixelSize, int binning);
    static void GetCalibrationStepSize(int FocalLength, double PixelSize, int binning, double GuideSpeed, int DesiredSteps,
                                       double Declination, int distance, double *pImageScale, int *pStepSize);
};
#include "ext_calstepmin.inc"
#include "ext_scopeconsts.inc"
#include "ext_scopelimit.inc"
#include "ext_spiral.inc"
#include "ext_calstep.inc"
#include "ext_calcheck.inc"

// ---- SHA-256 (FIPS 180-4), so the digests need no external tool ----
struct Sha256
{
    uint32_t h[8] = { 0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19 };
    uint8_t buf[64];
    size_t n = 0;
    uint64_t total = 0;
    static uint32_t rr(uint32_t x, int k) { return (x >> k) | (x << (32 - k)); }
    void block(const uint8_t *p)
    {
        static const uint32_t K[64] = {
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
            0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
            0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
            0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
            0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
            0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
            0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2 };
        uint32_t w[64];
        for (int i = 0; i < 16; i++) w[i] = (uint32_t) p[4 * i] << 24 | (uint32_t) p[4 * i + 1] << 16 | (uint32_t) p[4 * i + 2] << 8 | p[4 * i + 3];
        for (int i = 16; i < 64; i++)
        {
            uint32_t s0 = rr(w[i - 15], 7) ^ rr(w[i - 15], 18) ^ (w[i - 15] >> 3);
            uint32_t s1 = rr(w[i - 2], 17) ^ rr(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
        for (int i = 0; i < 64; i++)
        {
            uint32_t S1 = rr(e, 6) ^ rr(e, 11) ^ rr(e, 25), ch = (e & f) ^ (~e & g), t1 = hh + S1 + ch + K[i] + w[i];
            uint32_t S0 = rr(a, 2) ^ rr(a, 13) ^ rr(a, 22), mj = (a & b) ^ (a & c) ^ (b & c), t2 = S0 + mj;
            hh = g; g = f; f = e; e = d + t1; d = c; c = b; b = a; a = t1 + t2;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
    }
    void add(const std::string& s)
    {
        for (unsigned char ch : s)
        {
            buf[n++] = ch; total++;
            if (n == 64) { block(buf); n = 0; }
        }
    }
    std::string hex()
    {
        uint64_t bits = total * 8;
        buf[n++] = 0x80;
        if (n > 56) { while (n < 64) buf[n++] = 0; block(buf); n = 0; }
        while (n < 56) buf[n++] = 0;
        for (int i = 7; i >= 0; i--) buf[n++] = (uint8_t) (bits >> (8 * i));
        block(buf);
        char o[65];
        for (int i = 0; i < 8; i++) snprintf(o + 8 * i, 9, "%08x", h[i]);
        return std::string(o);
    }
};

// ---- the algorithm under test ----
static Mount g_mount;
static bool g_verbose = false;
struct Algo
{
    std::string name;
    std::unique_ptr<GuideAlgorithm> a;
    void make(const std::string& n)
    {
        name = n;
        pConfig->Profile.d.clear(); pConfig->Profile.i.clear(); pConfig->Profile.b.clear();
        if (n == "identity") a.reset(new GuideAlgorithmIdentity(&g_mount, GUIDE_RA));
        else if (n == "hysteresis") a.reset(new GuideAlgorithmHysteresis(&g_mount, GUIDE_RA));
        else if (n == "resistswitch") a.reset(new GuideAlgorithmResistSwitch(&g_mount, GUIDE_DEC));
        else if (n == "lowpass") a.reset(new GuideAlgorithmLowpass(&g_mount, GUIDE_RA));
        else if (n == "lowpass2") a.reset(new GuideAlgorithmLowpass2(&g_mount, GUIDE_RA));
        else if (n == "zfilter") a.reset(new GuideAlgorithmZFilter(&g_mount, GUIDE_RA));
        else { fprintf(stderr, "unknown algorithm %s\n", n.c_str()); exit(2); }
    }
    void set(const std::string& kv)
    {
        size_t e = kv.find('=');
        if (e == std::string::npos || !a->SetParam(kv.substr(0, e), atof(kv.c_str() + e + 1)))
        {
            // PHD2 itself clamps or refuses; a refusal is part of its behaviour and is printed
            if (g_verbose) fprintf(stderr, "SetParam(%s) refused\n", kv.c_str());
        }
    }
    // A short state string per algorithm: what the design note calls the state trace.
    std::string state()
    {
        char b[160];
        if (name == "hysteresis") snprintf(b, sizeof b, "%.17g", ((GuideAlgorithmHysteresis *) a.get())->m_lastMove);
        else if (name == "resistswitch") snprintf(b, sizeof b, "%d", ((GuideAlgorithmResistSwitch *) a.get())->m_currentSide);
        else if (name == "lowpass") snprintf(b, sizeof b, "%u", ((GuideAlgorithmLowpass *) a.get())->m_axisStats.GetCount());
        else if (name == "lowpass2")
            snprintf(b, sizeof b, "%u %d", ((GuideAlgorithmLowpass2 *) a.get())->m_axisStats.GetCount(), ((GuideAlgorithmLowpass2 *) a.get())->m_rejects);
        else if (name == "zfilter") snprintf(b, sizeof b, "%.17g", ((GuideAlgorithmZFilter *) a.get())->m_sumCorr);
        else b[0] = 0;
        return b;
    }
    std::string step(double in)
    {
        double out = a->result(in);
        char b[300];
        snprintf(b, sizeof b, "%.17g,%.17g,%s\n", in, out, state().c_str());
        return b;
    }
};

// ---- a scenario, as text lines ----
static std::string run_scenario(const std::string& text, Algo& al, const std::string& defaultAlgo = "")
{
    std::istringstream in(text);
    std::string line, out;
    if (!defaultAlgo.empty()) al.make(defaultAlgo);
    while (std::getline(in, line))
    {
        if (line.empty() || line[0] == '#') continue;
        if (line.compare(0, 5, "ALGO ") == 0) al.make(line.substr(5));
        else if (line.compare(0, 4, "SET ") == 0)
        {
            std::istringstream ss(line.substr(4));
            std::string kv;
            while (ss >> kv) al.set(kv);
        }
        else if (line == "RESET") { al.a->reset(); out += "RESET\n"; }
        else { if (line.compare(0, 3, "IN ") == 0) line = line.substr(3); out += al.step(atof(line.c_str())); }
    }
    return out;
}

// ---- a deterministic generator using only exact integer and + - * / arithmetic ----
struct Rng
{
    uint64_t s;
    explicit Rng(uint64_t seed) : s(seed) { }
    uint64_t next()
    {
        uint64_t z = (s += 0x9e3779b97f4a7c15ULL);
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
        z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
        return z ^ (z >> 31);
    }
    double uni() { return (double) (next() >> 11) * (1.0 / 9007199254740992.0); }
    double gauss() { double t = 0; for (int i = 0; i < 12; i++) t += uni(); return t - 6.0; }
};
static double psin(double ph) // a sine-like wave from + - * / only (Bhaskara), ph in cycles
{
    ph = ph - floor(ph);
    const double PI = 3.14159265358979323846;
    double x = 2.0 * PI * ph, sgn = 1.0;
    if (x > PI) { x -= PI; sgn = -1.0; }
    return sgn * 16.0 * x * (PI - x) / (5.0 * PI * PI - 4.0 * x * (PI - x));
}

struct ParamSet { const char *sets[8]; };
static const std::map<std::string, ParamSet> PARAMS = {
    { "hysteresis", { { "minMove=0.2 hysteresis=0.1 aggression=0.7", "minMove=0.15 hysteresis=0 aggression=1", "minMove=0.3 hysteresis=0.5 aggression=0.7",
                        "minMove=0.1 hysteresis=0.2 aggression=1.2", "minMove=0.5 hysteresis=0.9 aggression=2", "minMove=0 hysteresis=0.1 aggression=0.7",
                        "minMove=0.2 hysteresis=0.99 aggression=0.5", "minMove=1 hysteresis=0.3 aggression=0.9" } } },
    { "resistswitch", { { "minMove=0.2 aggression=1 fastSwitch=1", "minMove=0.15 aggression=0.7 fastSwitch=1", "minMove=0.3 aggression=1 fastSwitch=0",
                          "minMove=0.1 aggression=0.5 fastSwitch=1", "minMove=0.5 aggression=1 fastSwitch=1", "minMove=0 aggression=1 fastSwitch=1",
                          "minMove=0.2 aggression=0.3 fastSwitch=0", "minMove=1 aggression=0.9 fastSwitch=1" } } },
    { "lowpass", { { "minMove=0.2 slopeWeight=5", "minMove=0.15 slopeWeight=1", "minMove=0.3 slopeWeight=10", "minMove=0.1 slopeWeight=3",
                     "minMove=0.5 slopeWeight=8", "minMove=0 slopeWeight=5", "minMove=0.2 slopeWeight=15", "minMove=1 slopeWeight=2" } } },
    { "lowpass2", { { "minMove=0.2 aggressiveness=80", "minMove=0.15 aggressiveness=50", "minMove=0.3 aggressiveness=100", "minMove=0.1 aggressiveness=20",
                      "minMove=0.5 aggressiveness=80", "minMove=0 aggressiveness=80", "minMove=0.2 aggressiveness=120", "minMove=1 aggressiveness=60" } } },
    { "zfilter", { { "minMove=0.1 expFactor=2", "minMove=0.2 expFactor=1", "minMove=0.15 expFactor=3", "minMove=0.1 expFactor=5",
                     "minMove=0.3 expFactor=1.5", "minMove=0 expFactor=2", "minMove=0.1 expFactor=10", "minMove=0.5 expFactor=2.5" } } },
    { "identity", { { "", "", "", "", "", "", "", "" } } },
};
static const char *ALGOS[] = { "identity", "hysteresis", "resistswitch", "lowpass", "lowpass2", "zfilter" };

// The seeded closed-loop scenario: a pixel-space mount driven by the algorithm's own output.
// Disturbance (periodic error + drift + gusts + seeing), a Dec-like dead band, a reset every 400 frames.
static const int FRAMES = 5000, RESET_EVERY = 400, SCENARIOS = 200;
static void closed_loop(const std::string& algo, int s, std::string& text, std::string& head, int& lines, int frames = FRAMES)
{
    Algo al;
    al.make(algo);
    Rng r(0x5EED0000ULL + (uint64_t) s);
    double amp = 0.5 + 6.0 * r.uni(), period = 200.0 + 400.0 * r.uni(), ph0 = r.uni();
    double sigma = 0.05 + 0.8 * r.uni(), drift = (r.uni() - 0.5) * 0.01;
    double backlash = (s % 4 == 3) ? 0.5 + 2.0 * r.uni() : 0.0;
    const char *pset = PARAMS.at(algo).sets[s % 8];
    {
        std::istringstream ss(pset);
        std::string kv;
        while (ss >> kv) al.set(kv);
    }
    char b[512];
    snprintf(b, sizeof b, "# %s scenario %d params \"%s\" amp %.17g period %.17g sigma %.17g drift %.17g backlash %.17g\n", algo.c_str(), s, pset, amp, period, sigma, drift, backlash);
    text = b;
    double q = 0, p = 0, gust = 0, h = backlash / 2.0;
    lines = 0;
    for (int t = 0; t < frames; t++)
    {
        if (t > 0 && t % RESET_EVERY == 0) { al.a->reset(); text += "RESET\n"; }
        double g = 0;
        if (r.uni() < 0.01) g = (r.uni() < 0.5 ? -8.0 : 8.0);
        gust = gust * 0.9 + g;
        double in = amp * psin(((double) t) / period + ph0) + drift * (double) t + gust - p + sigma * r.gauss();
        snprintf(b, sizeof b, "%.6f", in); // a real log has a few decimals; this also pins the input text
        in = atof(b);
        std::string row = al.step(in);
        text += row;
        lines++;
        // the applied correction is the algorithm's output of this frame, read back from the row
        double o = atof(row.c_str() + row.find(',') + 1);
        // the mount cannot move further than its maximum pulse: an unstable parameter set must not run to infinity and NaN,
        // whose printed sign differs between C libraries (scenarios 20, 52, 84, 100, 124 and 140 of Hysteresis did)
        o = o > 50.0 ? 50.0 : (o < -50.0 ? -50.0 : o);
        q += o;
        if (q - p > h) p = q - h; else if (p - q > h) p = q + h;
    }
    size_t pos = 0;
    for (int i = 0; i < 32 && pos != std::string::npos; i++) { pos = text.find('\n', pos); if (pos != std::string::npos) pos++; }
    head = text.substr(0, pos == std::string::npos ? text.size() : pos);
}

// ---- boundary sequences ----
static double nx(double v, double to) { return nextafter(v, to); }
static void boundary(const std::string& algo, const char *pset, std::map<std::string, std::string>& files)
{
    const double INF = 1e300;
    char b[200];
    auto in = [&](std::string& t, double v) { snprintf(b, sizeof b, "IN %.17g\n", v); t += b; };
    std::string head = std::string("ALGO ") + algo + "\nSET " + pset + "\n";
    double mm = 0.2;
    {
        std::istringstream ss(pset);
        std::string kv;
        while (ss >> kv) if (kv.compare(0, 8, "minMove=") == 0) mm = atof(kv.c_str() + 8);
    }
    // 1 and 2: grids, continuous and with a reset before each value
    std::string t = head, t2 = head, t3 = head, t4 = head;
    for (int k = -50; k <= 50; k++) { in(t, k * 0.1); t2 += "RESET\n"; in(t2, k * 0.1); }
    for (int k = -1000; k <= 1000; k++) in(t3, k * 0.001);
    files["grid0.1-continuous"] = t; files["grid0.1-reset"] = t2; files["grid0.001-continuous"] = t3;
    // 3: the thresholds and their neighbours, alone and after a large input
    double vals[] = { mm, 3 * mm, 4 * mm, 0.0, 0.1, 1.0, 3.0, 5.0 };
    for (double v0 : vals)
        for (double sg : { 1.0, -1.0 })
            for (double d : { 0.0, -1.0, 1.0 })
            {
                double v = sg * v0;
                if (d < 0) v = nx(v, -INF); else if (d > 0) v = nx(v, INF);
                t4 += "RESET\n"; in(t4, v); t4 += "RESET\n"; in(t4, 5.0); in(t4, v);
            }
    files["thresholds"] = t4;
    // 4: histories built for |d| = 3 (Resist Switch), equal sums, runs of each sign
    std::string t5 = head;
    for (double v : { 3.0, nx(3.0, 0), nx(3.0, INF), 3 * mm, nx(3 * mm, 0), nx(3 * mm, INF), 0.25, 0.7, 1.4 })
        for (double sg : { 1.0, -1.0 })
            for (int n = 1; n <= 12; n++)
            {
                t5 += "RESET\n";
                for (int i = 0; i < n; i++) in(t5, sg * v);
                for (int i = 0; i < n; i++) in(t5, -sg * v);
            }
    files["histories"] = t5;
    // 5: reject runs of 3 and 4 after a warm-up (LowPass2), big steps (LowPass, ZFilter)
    std::string t6 = head;
    for (int run = 1; run <= 6; run++)
        for (double big : { 5.0, 4 * mm, nx(4 * mm, INF), nx(4 * mm, 0), -5.0 })
        {
            t6 += "RESET\n";
            for (int i = 0; i < 10; i++) in(t6, 0.05 * i);
            for (int i = 0; i < run; i++) in(t6, big);
            for (int i = 0; i < 4; i++) in(t6, 0.3);
        }
    files["reject-runs"] = t6;
}

static void mkdirs(const std::string& p) { std::string c = "mkdir -p '" + p + "'"; if (system(c.c_str()) != 0) exit(2); }
static void write_file(const std::string& p, const std::string& s) { std::ofstream f(p, std::ios::binary); f << s; }

static std::string hash(const std::string& s) { Sha256 h; h.add(s); return h.hex(); }

#include "vectors_output.h"

int main(int argc, char **argv)
{
    if (argc >= 2 && std::string(argv[1]) == "run")
    {
        std::stringstream ss;
        ss << std::cin.rdbuf();
        Algo al;
        g_verbose = true;
        Debug.capture = false;
        std::cout << run_scenario(ss.str(), al);
        return 0;
    }
    if (argc >= 4 && std::string(argv[1]) == "loop") // phd2-golden loop <algorithm> <scenario>: one closed-loop scenario on stdout
    {
        std::string text, head; int lines;
        closed_loop(argv[2], atoi(argv[3]), text, head, lines);
        std::cout << text;
        return 0;
    }
    if (argc >= 4 && std::string(argv[1]) == "output") // phd2-golden output move|transform|lock|minmove <n>: one output-stage vector on stdout
    {
        std::string k = argv[2]; int n = atoi(argv[3]);
        std::cout << (k == "move" ? move_vector(n) : k == "transform" ? transform_vector(n) : k == "lock" ? lock_vector(n) : minmove_vector(n));
        return 0;
    }
    if (argc < 3 || std::string(argv[1]) != "gen") { fprintf(stderr, "usage: %s gen <outdir> | run\n", argv[0]); return 2; }
    std::string od = argv[2];
    mkdirs(od + "/heads"); mkdirs(od + "/boundary"); mkdirs(od + "/misc");
    std::string digests;
    long steps = 0;

    // 1. seeded closed-loop scenarios
    for (const char *algo : ALGOS)
    {
        for (int s = 0; s < SCENARIOS; s++)
        {
            std::string text, head; int lines;
            closed_loop(algo, s, text, head, lines);
            char nm[80]; snprintf(nm, sizeof nm, "loop-%s-%03d", algo, s);
            digests += std::string(nm) + " " + hash(text) + " " + std::to_string(lines) + "\n";
            steps += lines;
            if (s < 2) write_file(od + "/heads/" + nm + ".head", head);
        }
    }
    // 2. boundary vectors, whole
    for (const char *algo : ALGOS)
    {
        std::map<std::string, std::string> files;
        boundary(algo, PARAMS.at(algo).sets[0], files);
        for (auto& f : files)
        {
            std::string out;
            Algo al;
            out = run_scenario(f.second, al);
            std::string nm = std::string("boundary-") + algo + "-" + f.first;
            write_file(od + "/boundary/" + nm + ".scenario", f.second);
            write_file(od + "/boundary/" + nm + ".csv", out);
            digests += nm + " " + hash(out) + " " + std::to_string((long) std::count(out.begin(), out.end(), '\n')) + "\n";
            steps += (long) std::count(out.begin(), out.end(), '\n');
        }
    }
    // 3. the smart default min move and the calibration distance, at 20 image scales
    {
        std::string sm = "# focal_mm,pixel_um,binning,image_scale,smart_min_move,cal_distance_px\n";
        for (int i = 0; i < 20; i++)
        {
            double scale = 0.2 + (10.0 - 0.2) * i / 19.0;
            int focal = 500; int bin = 1 + (i % 3 == 2);
            double pixel = scale * focal / (206.265 * bin);
            char b[200];
            snprintf(b, sizeof b, "%d,%.17g,%d,%.17g,%.17g,%d\n", focal, pixel, bin, MyFrame::GetPixelScale(pixel, focal, bin),
                     GuideAlgorithm::SmartDefaultMinMove(focal, pixel, bin), CalstepDialog::GetCalibrationDistance(focal, pixel, bin));
            sm += b;
        }
        write_file(od + "/misc/smartmove.csv", sm);
        digests += "misc-smartmove " + hash(sm) + " 20\n";
        // unknown optics: 0.2
        pFrame->focalLength = 0;
        char b[64]; snprintf(b, sizeof b, "%.17g\n", GuideAlgorithm::SmartDefaultMinMove());
        digests += std::string("misc-smartmove-unknown-optics ") + hash(b) + " 1\n";
        write_file(od + "/misc/smartmove-unknown-optics.csv", b);
    }
    // 3b. the Guiding Assistant's high-pass filter (1 s cutoff) and the sigma of its output, at five exposures (stage 4)
    {
        std::string hp;
        hp = "# exposure_s,index,input,hpf_output (every sample), then 'sigma' rows: exposure_s,sigma_of_hpf\n";
        std::string sig;
        for (double exposure : { 0.5, 1.0, 2.0, 3.0, 5.0 })
        {
            Rng r(0x4a5b00ULL + (uint64_t)(exposure * 10));
            HighPassFilter f(1.0, exposure);
            DescriptiveStats st;
            for (int i = 0; i < 300; i++)
            {
                double in = 0.8 * psin(i * exposure / 90.0) + 0.02 * i * exposure / 60.0 + 0.4 * r.gauss();
                double out = f.AddValue(in);
                st.AddValue(out);
                char b[120]; snprintf(b, sizeof b, "%.17g,%d,%.17g,%.17g\n", exposure, i, in, out);
                hp += b;
            }
            char b[80]; snprintf(b, sizeof b, "sigma,%.17g,%.17g\n", exposure, st.GetSigma());
            sig += b;
        }
        hp += sig;
        write_file(od + "/misc/hpf.csv", hp);
        digests += "misc-hpf " + hash(hp) + " 1505\n";
    }
    // 4. the calibration step calculator
    {
        std::string cs = "# focal_mm,pixel_um,binning,guide_speed,steps,dec_deg,distance_px,image_scale,step_ms\n";
        for (int i = 0; i < 20; i++)
            for (double dec : { 0.0, 30.0, 60.0 })
            {
                double scale = 0.2 + (10.0 - 0.2) * i / 19.0;
                int focal = 800; double pixel = scale * focal / 206.265;
                int dist = CalstepDialog::GetCalibrationDistance(focal, pixel, 1);
                double sc; int step;
                CalstepDialog::GetCalibrationStepSize(focal, pixel, 1, 0.5, CalstepDialog::DEFAULT_STEPS, dec, dist, &sc, &step);
                char b[220];
                snprintf(b, sizeof b, "%d,%.17g,1,0.5,%d,%.1f,%d,%.17g,%d\n", focal, pixel, (int) CalstepDialog::DEFAULT_STEPS, dec, dist, sc, step);
                cs += b;
            }
        write_file(od + "/misc/calstep.csv", cs);
        digests += "misc-calstep " + hash(cs) + " 60\n";
    }
    // 5. the spiral dither, first 200 steps, RA only and both axes
    for (int raOnly = 0; raOnly < 2; raOnly++)
    {
        DitherSpiral sp; sp.Reset();
        std::string t = "# dRA,dDec for amount 1.5\n";
        for (int i = 0; i < 200; i++)
        {
            double a, d; sp.GetDither(1.5, raOnly != 0, &a, &d);
            char b[100]; snprintf(b, sizeof b, "%.17g,%.17g\n", a, d); t += b;
        }
        std::string nm = raOnly ? "spiral-ra-only" : "spiral-both";
        write_file(od + "/misc/" + nm + ".csv", t);
        digests += "misc-" + nm + " " + hash(t) + " 200\n";
    }
    // 6. the calibration sanity checks at their edges
    {
        std::string t = "# case,issue,details\n";
        auto cal = [&](const char *name, double xAngle, double yAngle, double xRate, double yRate, double decDeg, int raSteps, int decSteps,
                       double oldYRate, double oldXAngle, double scale, double oldScale) {
            Scope sc;
            sc.testNewCal.xAngle = xAngle; sc.testNewCal.yAngle = yAngle; sc.testNewCal.xRate = xRate; sc.testNewCal.yRate = yRate;
            sc.testNewCal.declination = decDeg > 900 ? UNKNOWN_DECLINATION : radians(decDeg);
            sc.testNewDetails.raStepCount = raSteps; sc.testNewDetails.decStepCount = decSteps;
            sc.testNewDetails.raGuideSpeed = 0.5; sc.testNewDetails.decGuideSpeed = 0.5; sc.testNewDetails.imageScale = scale;
            Calibration oc; oc.isValid = oldYRate > 0; oc.yRate = oldYRate; oc.xAngle = oldXAngle;
            CalibrationDetails od2; od2.imageScale = oldScale;
            Debug.text.clear(); Debug.capture = true;
            sc.SanityCheckCalibration(oc, od2);
            Debug.capture = false;
            std::string det;
            size_t p = Debug.text.find("Calibration alert details: ");
            if (p != std::string::npos) det = Debug.text.substr(p + 27, Debug.text.find('\n', p) - p - 27);
            char b[400]; snprintf(b, sizeof b, "%s,%d,%s\n", name, (int) sc.m_lastCalibrationIssue, det.c_str());
            t += b;
        };
        const double D = M_PI / 180.0;
        for (int st : { 3, 4, 5 }) { char n[40]; snprintf(n, sizeof n, "ra-steps-%d", st); cal(n, 0, M_PI / 2, 0.001, 0.001, 0, st, 10, 0, 0, 1, 1); }
        for (int st : { 0, 1, 3, 4 }) { char n[40]; snprintf(n, sizeof n, "dec-steps-%d", st); cal(n, 0, M_PI / 2, 0.001, 0.001, 0, 10, st, 0, 0, 1, 1); }
        for (double e : { 12.25, 12.5, 12.75, 0.0, -12.75 }) { char n[40]; snprintf(n, sizeof n, "ortho-%.2f", e); cal(n, 0, M_PI / 2 + e * D, 0.001, 0.001, 0, 10, 10, 0, 0, 1, 1); }
        for (double r : { 0.99, 1.19, 1.2, 1.21, 1.3 }) { char n[40]; snprintf(n, sizeof n, "rate-ratio-%.2f", r); cal(n, 0, M_PI / 2, 0.001, 0.001 / r, 0, 10, 10, 0, 0, 1, 1); }
        for (double dd : { 0.0, 59.9, 60.0, 60.1 }) { char n[40]; snprintf(n, sizeof n, "dec-%.1f", dd); cal(n, 0, M_PI / 2, 0.001 * cos(radians(dd)) * 1.6, 0.001, dd, 10, 10, 0, 0, 1, 1); }
        cal("dec-unknown", 0, M_PI / 2, 0.001, 0.0005, 999, 10, 10, 0, 0, 1, 1);
        for (double q : { 0.79, 0.81, 1.19, 1.21 }) { char n[40]; snprintf(n, sizeof n, "vs-previous-%.2f", q); cal(n, 0, M_PI / 2, 0.001, 0.001, 999, 10, 10, 0.001 * q, 0, 1, 1); }
        cal("vs-previous-other-scale", 0, M_PI / 2, 0.001, 0.001, 999, 10, 10, 0.0015, 0, 1, 1.2);
        cal("vs-previous-other-angle", 0, M_PI / 2, 0.001, 0.001, 999, 10, 10, 0.0015, 6 * D, 1, 1);
        write_file(od + "/misc/calcheck.csv", t);
        digests += "misc-calcheck " + hash(t) + " " + std::to_string((long) std::count(t.begin(), t.end(), '\n') - 1) + "\n";
    }
    // 6b. ZFilter (stage 2.3): the filter's coefficients for the expFactors that matter (the Butterworth / Bessel switch is at 1.5) and the first
    //     500 frames of the closed loop of each of the eight parameter sets, whole. They are what the Rust port, which derives its own
    //     coefficients, is compared with within a tolerance (plan section 4.1); the C runtime makes their last bits differ, so their digests are
    //     kept per platform like the other ZFilter ones.
    {
        std::string t = "# expFactor,design,order,gain,xcoeffs(5),ycoeffs(5)\n";
        for (double ef : { 1.0, 1.25, 1.49, 1.5, 1.51, 2.0, 2.5, 3.0, 5.0, 10.0, 20.0 })
        {
            Algo al;
            al.make("zfilter");
            GuideAlgorithmZFilter *z = (GuideAlgorithmZFilter *) al.a.get();
            z->SetParam("expFactor", ef);
            char b[600];
            snprintf(b, sizeof b, "%.17g,%s,%d,%.17g", ef, z->m_pFactory->getname().c_str(), z->m_order, z->m_gain);
            t += b;
            for (double v : z->m_xcoeff) { snprintf(b, sizeof b, ",%.17g", v); t += b; }
            for (double v : z->m_ycoeff) { snprintf(b, sizeof b, ",%.17g", v); t += b; }
            t += "\n";
        }
        write_file(od + "/misc/zfilter-coeffs.csv", t);
        digests += "misc-zfilter-coeffs " + hash(t) + " 11\n";
        std::string loops;
        long rows = 0;
        for (int s = 0; s < 8; s++)
        {
            std::string text, head; int lines;
            closed_loop("zfilter", s, text, head, lines, 500);
            loops += text;
            rows += (long) std::count(text.begin(), text.end(), '\n');
        }
        write_file(od + "/misc/zfilter-loops.csv", loops);
        digests += "misc-zfilter-loops " + hash(loops) + " " + std::to_string(rows) + "\n";
    }
    // 7. the output stage, the lock reflections and the Guiding Assistant's min move (vectors_output.h)
    gen_output_vectors(od, digests, steps);
    write_file(od + "/digests.txt", digests);
    fprintf(stderr, "steps through PHD2's algorithms: %ld\n", steps);
    return 0;
}
