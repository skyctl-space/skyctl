// SkyCtl's golden vectors for PHD2's output stage (MIT, SkyCtl's own code). Included by harness.cpp.
//
// What is driven here is PHD2's own code, as verbatim extracts (ranges.txt): Mount::MoveOffset, the camera/mount
// transforms, Scope::MoveAxis with its per-axis cap and the limit alert, Guider::MoveLockPosition (the lock reflections)
// and the Guiding Assistant's min-move recommendation (GuidingAsstWin::GetMinMoveRecs). The classes around them are the
// shim's (shim/phd.h). Inputs come from the seeded generator of harness.cpp (exact arithmetic only).
//
// The transforms use cos, sin, atan2 and hypot, whose last bits depend on the C runtime. Every value that passes through
// them is printed to 9 decimals (fx), so the text, and its digest, is the same on every platform; the Rust port is
// compared with a tolerance of 1e-9 there. Rounded results (milliseconds, directions) do not depend on the last bits
// except exactly on a rounding boundary, and the seeded inputs never sit on one (the boundary vectors bypass the transform).

// ---- the extracts that define PHD2's member functions ----
#include "ext_scopedefaults.inc"
#include "ext_scopewarncount.inc"
#include "ext_scopelimitalert.inc"
#include "ext_scopemoveaxis.inc"
#include "ext_mountmoveoffset.inc"
#include "ext_mounttransforms.inc"
#include "ext_guideredgedist.inc"
#include "ext_guiderrecenter.inc"
#include "ext_guidermovelock.inc"
#include "ext_guidervalidlock.inc"
#include "ext_guidermaxmove.inc"
#include "ext_minmoverecs.inc"
#include "ext_camerapixscale.inc"

time_t g_shim_now = 0;
Mount *pMount = nullptr;

wxString DumpMoveOptionBits(unsigned int o)
{
    std::string s;
    if (o & MOVEOPT_ALGO_RESULT) s += "RESULT,";
    if (o & MOVEOPT_ALGO_DEDUCE) s += "DEDUCE,";
    if (o & MOVEOPT_USE_BLC) s += "BLC,";
    if (o & MOVEOPT_GRAPH) s += "GRAPH,";
    if (o & MOVEOPT_MANUAL) s += "MANUAL,";
    return wxString(s);
}

// ---- helpers ----
static std::string fx(double v)
{
    char b[64];
    snprintf(b, sizeof b, "%.9f", v);
    std::string s = b;
    if (s == "-0.000000000") s = "0.000000000";
    return s;
}
static double r6(double v) { char b[64]; snprintf(b, sizeof b, "%.6f", v); return atof(b); }
static std::string istr(long v) { return std::to_string(v); }

// A calibration as Mount::SetCalibration leaves the mount: the lines that set the rate and the angles are an extract
// (a member of a class derived from Mount, so that the extract's bare names resolve).
struct CalSetter : Mount
{
    void apply(const Calibration& cal)
    {
        m_cal = cal;
        m_cal.isValid = true;
#include "ext_mountsetcal.inc"
        m_calibrated = true;
    }
};
static void set_cal(Mount& m, const Calibration& cal) { static_cast<CalSetter&>(m).apply(cal); }

static void rand_cal(Rng& r, int kind, Calibration& c)
{
    const double PI = 3.14159265358979323846;
    double xa = PI * (2.0 * r.uni() - 1.0);
    double e = (r.uni() - 0.5) * 0.4;
    double ya = kind == 0 ? xa + PI / 2 : kind == 1 ? xa - PI / 2 : kind == 2 ? xa + PI / 2 + e : xa - PI / 2 + e;
    c = Calibration();
    c.xAngle = norm_angle(xa);
    c.yAngle = norm_angle(ya);
    c.xRate = 0.0005 + 0.01 * r.uni();
    c.yRate = c.xRate * (0.4 + 1.2 * r.uni());
    c.declination = UNKNOWN_DECLINATION;
    c.rotatorAngle = 0;
    c.binning = 1;
    c.pierSide = PIER_SIDE_UNKNOWN;
    c.raGuideParity = GUIDE_PARITY_UNKNOWN;
    c.decGuideParity = GUIDE_PARITY_UNKNOWN;
}

static GuideAlgorithm *make_algo(const std::string& n, GuideAxis ax, Mount *m);
struct DeduceIdentity : GuideAlgorithmIdentity
{
    double deduce = 0.0;
    DeduceIdentity(Mount *m, GuideAxis a) : GuideAlgorithmIdentity(m, a) { }
    double deduceResult() override { return deduce; }
};
static GuideAlgorithm *make_algo(const std::string& n, GuideAxis ax, Mount *m)
{
    pConfig->Profile.d.clear(); pConfig->Profile.i.clear(); pConfig->Profile.b.clear();
    if (n == "identity") return new GuideAlgorithmIdentity(m, ax);
    if (n == "deduce") return new DeduceIdentity(m, ax);
    if (n == "hysteresis") return new GuideAlgorithmHysteresis(m, ax);
    if (n == "resistswitch") return new GuideAlgorithmResistSwitch(m, ax);
    if (n == "lowpass") return new GuideAlgorithmLowpass(m, ax);
    if (n == "lowpass2") return new GuideAlgorithmLowpass2(m, ax);
    if (n == "zfilter") return new GuideAlgorithmZFilter(m, ax);
    fprintf(stderr, "unknown algorithm %s\n", n.c_str());
    exit(2);
}
static void set_params(GuideAlgorithm *a, const std::string& algo, int s)
{
    auto it = PARAMS.find(algo);
    if (it == PARAMS.end()) return;
    // Hysteresis set 4 (aggression 2, hysteresis 0.9) has a gain of 1.8 on its own last move: fed for 60 frames it reaches 1e8, where a
    // one-bit difference in a cos or sin (C library) would show in the printed digits. Use set 3 instead.
    if (algo == "hysteresis" && s % 8 == 4) s = 3;
    std::istringstream ss(it->second.sets[s % 8]);
    std::string kv;
    while (ss >> kv)
    {
        size_t e = kv.find('=');
        a->SetParam(kv.substr(0, e), atof(kv.c_str() + e + 1));
    }
}

// A scope whose Guide() records the pulses it is asked for and can be told to fail.
struct TestScope : Scope
{
    std::vector<std::pair<int, int> > calls;
    long failAtCall = -1;
    MOVE_RESULT failResult = MOVE_ERROR;
    long ncalls = 0;
    MOVE_RESULT Guide(GUIDE_DIRECTION d, int dur) override
    {
        calls.push_back(std::make_pair((int) d, dur));
        return ncalls++ == failAtCall ? failResult : MOVE_OK;
    }
};
static std::string calls_str(const TestScope& sc)
{
    std::string s;
    for (auto& c : sc.calls) s += std::string(s.empty() ? "" : "|") + DirectionChar((GUIDE_DIRECTION) c.first) + ":" + istr(c.second);
    return s.empty() ? "-" : s;
}
static std::string alerts_str()
{
    std::string s;
    for (auto& a : pFrame->alerts) s += std::string(s.empty() ? "" : "|") + a.first + "=" + a.second;
    return s.empty() ? "-" : s;
}

// One MoveOffset, as a line of text.
static std::string move_line(TestScope& sc, int step, const PHD_Point& cam, const PHD_Point *preset, unsigned opts)
{
    GuiderOffset ofs;
    ofs.cameraOfs = cam;
    if (preset) ofs.mountOfs = *preset;
    sc.calls.clear();
    pFrame->alerts.clear();
    pFrame->m_frameCounter = step + 1;
    sc.m_lastStep.frameNumber = -1;
    Mount::MOVE_RESULT res = sc.MoveOffset(&ofs, opts);
    const GuideStepInfo& i = sc.m_lastStep;
    std::string l = istr(step) + "," + istr(opts) + "," + fx(cam.X) + "," + fx(cam.Y) + ",";
    l += ofs.mountOfs.IsValid() ? fx(ofs.mountOfs.X) + "," + fx(ofs.mountOfs.Y) : std::string("-,-");
    if (i.frameNumber < 0)
        l += ",nostep";
    else
        l += "," + fx(i.guideDistanceRA) + "," + fx(i.guideDistanceDec) + "," + istr(i.durationRA) + "," + DirectionChar((GUIDE_DIRECTION) i.directionRA) + "," +
            istr(i.raLimited) + "," + istr(i.durationDec) + "," + DirectionChar((GUIDE_DIRECTION) i.directionDec) + "," + istr(i.decLimited);
    l += "," + istr((int) res) + "," + calls_str(sc) + "," + alerts_str() + "\n";
    return l;
}

// 1. the transforms: camera -> mount -> camera, for 200 seeded calibrations of the four kinds
static std::string transform_vector(int s)
{
    Rng r(0xA11CE000ULL + (uint64_t) s);
    Calibration c;
    rand_cal(r, s % 4, c);
    Mount m;
    set_cal(m, c);
    char b[400];
    snprintf(b, sizeof b, "# transform %d kind %d xAngle %.17g yAngle %.17g yAngleError %.17g\n", s, s % 4, c.xAngle, c.yAngle, m.m_yAngleError);
    std::string t = b;
    for (int k = 0; k < 25; k++)
    {
        double x, y;
        if (k == 0) { x = 1; y = 0; } else if (k == 1) { x = 0; y = 1; } else if (k == 2) { x = 0; y = 0; } else if (k == 3) { x = -3; y = 0; }
        else { double mag = 20.0 * r.uni(), th = 6.283185307179586 * r.uni(); x = r6(mag * psin(th / 6.283185307179586 + 0.25)); y = r6(mag * psin(th / 6.283185307179586)); }
        PHD_Point cam(x, y), mnt, back;
        bool e1 = m.TransformCameraCoordinatesToMountCoordinates(cam, mnt, k == 0);
        bool e2 = !e1 && m.TransformMountCoordinatesToCameraCoordinates(mnt, back, k == 0);
        t += istr(k) + "," + fx(x) + "," + fx(y) + "," + istr(e1) + "," + (e1 ? "-,-" : fx(mnt.X) + "," + fx(mnt.Y)) + "," + (e1 || e2 ? "-,-" : fx(back.X) + "," + fx(back.Y)) + "\n";
    }
    // an invalid point is refused, not moved
    PHD_Point bad, out;
    t += std::string("invalid,") + istr(m.TransformCameraCoordinatesToMountCoordinates(bad, out)) + "," + istr(out.IsValid()) + "\n";
    return t;
}

// 2. the output stage: seeded guide steps through MoveOffset with real algorithms, caps, guide modes and failures
static std::string move_vector(int s)
{
    Rng r(0xB0B00000ULL + (uint64_t) s);
    g_shim_now = 10000000L * (s + 1);
    TestScope sc;
    Calibration c;
    rand_cal(r, s % 4, c);
    set_cal(sc, c);
    static const int MAXES[] = { 2500, 150, 50, 8000, 500, 1000 };
    int maxRa = s % 7 == 6 ? 50 + (int) (7950 * r.uni()) : MAXES[s % 6];
    int maxDec = s % 5 == 4 ? 50 + (int) (7950 * r.uni()) : MAXES[(s / 2) % 6];
    sc.m_maxRaDuration = maxRa;
    sc.m_maxDecDuration = maxDec;
    sc.m_decGuideMode = s % 9 == 3 ? DEC_NONE : s % 9 == 5 ? DEC_NORTH : s % 9 == 7 ? DEC_SOUTH : DEC_AUTO;
    sc.canPulseGuide = s % 3 != 0;
    if (s % 3 == 1) sc.DeferPulseLimitAlertCheck();
    static const char *RA_ALGOS[] = { "identity", "hysteresis", "lowpass", "lowpass2", "hysteresis" };
    static const char *DEC_ALGOS[] = { "identity", "resistswitch", "lowpass", "identity", "hysteresis" };
    std::string raName = RA_ALGOS[s % 5], decName = DEC_ALGOS[s % 5];
    if (s % 5 == 0) { raName = "deduce"; decName = "deduce"; }
    std::unique_ptr<GuideAlgorithm> ra(make_algo(raName, GUIDE_RA, &sc)), dec(make_algo(decName, GUIDE_DEC, &sc));
    set_params(ra.get(), raName, s);
    set_params(dec.get(), decName, s / 3);
    sc.m_pXGuideAlgorithm = ra.get();
    sc.m_pYGuideAlgorithm = dec.get();
    double sigma = 0.2 + 3.0 * r.uni();
    bool persistent = s % 4 == 2;               // a large offset that is never corrected: the caps and the alert
    double px = 150.0 * (r.uni() - 0.5), py = 150.0 * (r.uni() - 0.5);
    int dt = 1 + (s % 5) * 7;                   // seconds between frames
    bool disableLate = s % 10 == 9;
    if (s % 6 == 5) { sc.failAtCall = 9 + s % 5; sc.failResult = Mount::MOVE_ERROR_SLEWING; }
    if (s % 11 == 10) { sc.failAtCall = 4; sc.failResult = Mount::MOVE_ERROR; }
    char b[600];
    snprintf(b, sizeof b, "# move %d cal xAngle %.17g yAngle %.17g xRate %.17g yRate %.17g ra %s dec %s maxRa %d maxDec %d decMode %d canPulse %d persistent %d dt %d\n", s,
             c.xAngle, c.yAngle, c.xRate, c.yRate, raName.c_str(), decName.c_str(), maxRa, maxDec, (int) sc.m_decGuideMode, (int) sc.canPulseGuide, (int) persistent, dt);
    std::string t = b;
    static const unsigned OPTS[] = { MOVEOPTS_GUIDE_STEP, MOVEOPTS_GUIDE_STEP, MOVEOPTS_GUIDE_STEP, MOVEOPTS_GUIDE_STEP, MOVEOPTS_CALIBRATION_MOVE,
                                      MOVEOPT_MANUAL, MOVEOPTS_DEDUCED_MOVE, MOVEOPTS_RECOVERY_MOVE };
    for (int k = 0; k < 60; k++)
    {
        g_shim_now += dt;
        if (disableLate && k == 30) sc.m_guidingEnabled = false;
        if (disableLate && k == 45) sc.m_guidingEnabled = true;
        double x, y;
        if (persistent) { x = px + 0.3 * r.gauss(); y = py + 0.3 * r.gauss(); }
        else
        {
            x = sigma * r.gauss(); y = sigma * r.gauss();
            if (r.uni() < 0.04) { x += 400.0 * (r.uni() - 0.5); y += 400.0 * (r.uni() - 0.5); }
        }
        x = r6(x); y = r6(y);
        unsigned opts = OPTS[(int) (r.uni() * 8.0) % 8];
        if (s % 3 == 2 && opts == MOVEOPTS_DEDUCED_MOVE) opts = MOVEOPTS_GUIDE_STEP;
        if (raName == "deduce") { static_cast<DeduceIdentity *>(ra.get())->deduce = r6(10.0 * (r.uni() - 0.5)); static_cast<DeduceIdentity *>(dec.get())->deduce = r6(10.0 * (r.uni() - 0.5)); }
        t += move_line(sc, k, PHD_Point(x, y), nullptr, opts);
    }
    return t;
}

// 3. rounding: floor(x + 0.5), no minimum pulse, the cap per axis (the mount offset is given, so no transform is involved)
static std::string rounding_vector()
{
    const double INF = 1e300;
    std::string t = "# rate,decMode,maxRa,maxDec,then rows of MoveOffset with a given mount offset and the identity algorithm\n";
    g_shim_now = 3000000000L; // after every move scenario: AlertLimitReached keeps a static time of its last alert
    for (double rate : { 0.5, 0.25, 0.0078125 })
        for (int mode : { (int) DEC_AUTO, (int) DEC_NORTH, (int) DEC_SOUTH, (int) DEC_NONE })
        {
            TestScope sc;
            Calibration c;
            c.xAngle = 0; c.yAngle = 1.5707963267948966; c.xRate = rate; c.yRate = rate; c.isValid = true;
            set_cal(sc, c);
            sc.m_decGuideMode = (DEC_GUIDE_MODE) mode;
            sc.m_maxRaDuration = 40; sc.m_maxDecDuration = 40;
            sc.DeferPulseLimitAlertCheck();
            std::unique_ptr<GuideAlgorithm> ra(make_algo("identity", GUIDE_RA, &sc)), dec(make_algo("identity", GUIDE_DEC, &sc));
            sc.m_pXGuideAlgorithm = ra.get(); sc.m_pYGuideAlgorithm = dec.get();
            char b[120]; snprintf(b, sizeof b, "# rate %.17g decMode %d maxRa 40 maxDec 40\n", rate, mode); t += b;
            int step = 0;
            for (int n = 0; n <= 42; n++)
                for (double sg : { 1.0, -1.0 })
                    for (int d = -1; d <= 1; d++)
                    {
                        double v = sg * (n + 0.5) * rate;
                        if (d < 0) v = nextafter(v, -INF); else if (d > 0) v = nextafter(v, INF);
                        // the same value on X only, on Y only, and both
                        PHD_Point m1(v, 0.0), m2(0.0, v), m3(v, -v);
                        t += move_line(sc, step++, PHD_Point(0, 0), &m1, MOVEOPTS_GUIDE_STEP);
                        t += move_line(sc, step++, PHD_Point(0, 0), &m2, MOVEOPTS_GUIDE_STEP);
                        t += move_line(sc, step++, PHD_Point(0, 0), &m3, MOVEOPTS_GUIDE_STEP);
                    }
            // zero, tiny, and a calibration move (no cap, no algorithm)
            for (double v : { 0.0, 1e-300, -1e-300, 0.49 * rate, 0.5 * rate, 100.0 * rate })
            {
                PHD_Point m1(v, v);
                t += move_line(sc, step++, PHD_Point(0, 0), &m1, MOVEOPTS_GUIDE_STEP);
                t += move_line(sc, step++, PHD_Point(0, 0), &m1, MOVEOPTS_CALIBRATION_MOVE);
                t += move_line(sc, step++, PHD_Point(0, 0), &m1, MOVEOPT_MANUAL);
            }
        }
    return t;
}

// 4. the limit alert: the cap, the count of consecutive limited pulses in one direction, the 30 s rate limit, the 120 s grace,
//    the default / lowered / maximum wording, with and without pulse guiding
static std::string limit_vector(int axisIsDec, int maxIdx)
{
    static const int MAXES[] = { 50, 150, 2499, 2500, 2501, 5000, 7999, 8000 };
    int maxv = MAXES[maxIdx];
    std::string t = std::string("# limit alert axis ") + (axisIsDec ? "dec" : "ra") + " max " + istr(maxv) + "\n";
    int idx = 0;
    for (int canPulse : { 1, 0 })
        for (int defer : { 0, 1 })
            for (int dt : { 1, 10, 31, 150 })
            {
                g_shim_now = 4000000000L + 100000L * (long) (axisIsDec * 1000 + maxIdx * 100 + idx++);
                TestScope sc;
                sc.canPulseGuide = canPulse != 0;
                sc.m_maxRaDuration = maxv; sc.m_maxDecDuration = maxv;
                if (defer) sc.DeferPulseLimitAlertCheck();
                t += "# canPulse " + istr(canPulse) + " defer " + istr(defer) + " dt " + istr(dt) + "\n";
                for (int k = 0; k < 14; k++)
                {
                    g_shim_now += dt;
                    bool big = k >= 2 && k <= 11;
                    GUIDE_DIRECTION dir = axisIsDec ? (k == 10 ? SOUTH : NORTH) : (k == 10 ? EAST : WEST);
                    if (k == 13) dir = axisIsDec ? SOUTH : EAST;
                    int want = big ? maxv + 100 : 20;
                    pFrame->alerts.clear();
                    sc.calls.clear();
                    MoveResultInfo info;
                    Mount::MOVE_RESULT res = sc.MoveAxis(dir, want, MOVEOPTS_GUIDE_STEP, &info);
                    int cnt = axisIsDec ? sc.m_decLimitReachedCount : sc.m_raLimitReachedCount;
                    GUIDE_DIRECTION ld = axisIsDec ? sc.m_decLimitReachedDirection : sc.m_raLimitReachedDirection;
                    t += istr(k) + "," + DirectionChar(dir) + "," + istr(want) + "," + istr(info.amountMoved) + "," + istr(info.limited) + "," + istr((int) res) + "," +
                        istr(cnt) + "," + DirectionChar(ld) + "," + calls_str(sc) + "," + alerts_str() + "\n";
                }
            }
    return t;
}

// 5. the lock reflections: MoveLockPosition near the frame edge
static std::string lock_vector(int s)
{
    Rng r(0x10C4000ULL + (uint64_t) s);
    static const int W[] = { 640, 1280, 1936, 3096, 1024 }, H[] = { 480, 960, 1216, 2080, 1024 }, SR[] = { 7, 15, 15, 20, 30 };
    int fmt = s % 5;
    TestScope sc;
    Calibration c;
    rand_cal(r, (s / 5) % 4, c);
    set_cal(sc, c);
    pMount = &sc;
    GuiderMultiStar g;
    g.image.Size = wxSize(W[fmt], H[fmt]);
    g.m_searchRegion = SR[fmt];
    g.m_fastRecenterEnabled = s % 2 == 0;
    double margin = g.m_searchRegion + 1.0;
    char b[400];
    snprintf(b, sizeof b, "# lock %d frame %dx%d search %d fast %d xAngle %.17g yAngle %.17g\n", s, W[fmt], H[fmt], g.m_searchRegion, (int) g.m_fastRecenterEnabled, c.xAngle, c.yAngle);
    std::string t = b;
    for (int k = 0; k < 20; k++)
    {
        // a star position: anywhere, or within a few pixels of an edge or corner
        double x = r6(margin + (W[fmt] - 2 * margin) * r.uni()), y = r6(margin + (H[fmt] - 2 * margin) * r.uni());
        double u = r.uni();
        if (u < 0.5)
        {
            double e = r6(margin + 6.0 * r.uni() - 2.0);
            int side = (int) (r.uni() * 4.0) % 4;
            if (side == 0) x = e; else if (side == 1) x = W[fmt] - e; else if (side == 2) y = e; else y = H[fmt] - e;
            if (r.uni() < 0.4) { double e2 = r6(margin + 6.0 * r.uni() - 2.0); if (side < 2) y = r.uni() < 0.5 ? e2 : H[fmt] - e2; else x = r.uni() < 0.5 ? e2 : W[fmt] - e2; }
        }
        double mag = (k % 4 == 3) ? 40.0 * r.uni() : 6.0 * r.uni();
        double th = r.uni();
        double dx = r6(mag * psin(th + 0.25)), dy = r6(mag * psin(th));
        if (k == 0) { dx = 0; dy = 0; }
        g.m_lockPosition = PHD_Point(x, y);
        g.m_avgDistance = g.m_avgDistanceLong = g.m_avgDistanceRA = g.m_avgDistanceLongRA = 0;
        PHD_Point delta(dx, dy);
        bool err = g.MoveLockPosition(delta);
        t += istr(k) + "," + fx(x) + "," + fx(y) + "," + fx(dx) + "," + fx(dy) + "," + istr(err) + "," + fx(g.m_lockPosition.X) + "," + fx(g.m_lockPosition.Y) + "," +
            istr(g.IsValidLockPosition(g.m_lockPosition)) + "," + fx(g.m_avgDistance) + "," + fx(g.m_avgDistanceRA);
        if (g.m_fastRecenterEnabled && g.m_ditherRecenterStep.IsValid())
            t += "," + istr(g.m_ditherRecenterDir.x) + "," + istr(g.m_ditherRecenterDir.y) + "," + fx(g.m_ditherRecenterStep.X) + "," + fx(g.m_ditherRecenterStep.Y);
        t += "\n";
        g.m_ditherRecenterStep.Invalidate();
    }
    // an uncalibrated mount and an invalid delta are refused
    sc.m_calibrated = false;
    PHD_Point d1(1, 1);
    t += "uncalibrated," + istr(g.MoveLockPosition(d1)) + "\n";
    sc.m_calibrated = true;
    PHD_Point bad;
    t += "invalid," + istr(g.MoveLockPosition(bad)) + "\n";
    pMount = nullptr;
    return t;
}

// 6. the Guiding Assistant's min-move recommendation (pixel scale, multi-star, encoders, long runs, the sanity check)
struct MinMoveCase { int focal; double pixelUm; int binning; int seconds; double dt; double sigma; double driftPxMin; bool multi; bool enc; };
static std::string minmove_run(const MinMoveCase& k, Rng& r, const char *name)
{
    pFrame->focalLength = k.focal;
    pCamera->pixel = k.pixelUm;
    pCamera->bin = k.binning;
    GuidingAsstWin w;
    w.origMultistarMode = k.multi;
    Mount m;
    m.hpEncoders = k.enc;
    pMount = &m;
    double per = 40.0 + 200.0 * r.uni(), amp = 0.3 * k.sigma * 4.0 * r.uni(), ph0 = r.uni();
    double t = 0.0;
    int n = 0;
    while (t <= k.seconds)
    {
        double pos = amp * psin(t / per + ph0) + k.driftPxMin * t / 60.0 + k.sigma * r.gauss();
        char bb[64]; snprintf(bb, sizeof bb, "%.6f", pos); pos = atof(bb);
        w.m_decAxisStats.AddGuideInfo(t, pos, 0.0);
        n++;
        t += k.dt * (0.8 + 0.4 * r.uni());
        snprintf(bb, sizeof bb, "%.3f", t); t = atof(bb);
    }
    double ra = 0, dec = 0;
    Debug.text.clear(); Debug.capture = false;
    w.GetMinMoveRecs(ra, dec);
    pMount = nullptr;
    char b[400];
    snprintf(b, sizeof b, "%s,%d,%.17g,%d,%d,%d,%.17g,%.17g,%.17g,%d,%d,%.17g,%.17g\n", name, k.focal, k.pixelUm, k.binning, n, k.seconds, k.dt, k.sigma, k.driftPxMin, (int) k.multi, (int) k.enc, ra, dec);
    return b;
}
static std::string minmove_vector(int s)
{
    Rng r(0x3314000ULL + (uint64_t) s);
    MinMoveCase k;
    static const int FOC[] = { 400, 600, 800, 1000, 1200, 2000, 0 };
    k.focal = FOC[s % 7];
    k.pixelUm = 2.4 + 6.6 * r.uni();
    k.binning = 1 + (s % 3 == 2);
    static const int SECS[] = { 30, 60, 100, 120, 143, 144, 145, 200, 300, 600, 1200 };
    k.seconds = SECS[s % 11];
    k.dt = 1.0 + 2.0 * r.uni();
    k.sigma = s % 13 == 12 ? 2.0 + 3.0 * r.uni() : 0.05 + 0.9 * r.uni();
    k.driftPxMin = s % 4 == 0 ? 0.0 : 0.5 * (r.uni() - 0.5) * (s % 4);
    k.multi = s % 5 == 0;
    k.enc = s % 9 == 0;
    char nm[40]; snprintf(nm, sizeof nm, "case%03d", s);
    return "# name,focal_mm,pixel_um,binning,samples,seconds,dt,sigma_px,drift_px_per_min,multistar,encoders,rec_ra,rec_dec\n" + minmove_run(k, r, nm);
}
// the edges: two samples, one sample, the 1.5 arc-second scale where the multiplier changes, the 1.25 arc-second sanity check
static std::string minmove_edges()
{
    std::string t = "# name,focal_mm,pixel_um,binning,samples,seconds,dt,sigma_px,drift_px_per_min,multistar,encoders,rec_ra,rec_dec\n";
    Rng r(0x3314ED6ULL);
    // image scale = 206.265 * pixel / focal: choose the pixel size for scales just below, at and just above 1.5 and for the sanity limit
    for (double scale : { 1.4999, 1.5, 1.5001, 1.24, 1.26, 0.3, 6.0 })
        for (double sigma : { 0.05, 0.3, 0.6, 1.1 })
        {
            MinMoveCase k{ 1000, scale * 1000.0 / 206.265, 1, 100, 2.0, sigma, 0.0, false, false };
            char nm[60]; snprintf(nm, sizeof nm, "scale%.4f-sigma%.2f", scale, sigma);
            t += minmove_run(k, r, nm);
        }
    for (int secs : { 0, 1, 2, 3 })
    {
        MinMoveCase k{ 800, 3.75, 1, secs, 1.0, 0.3, 0.0, false, false };
        char nm[40]; snprintf(nm, sizeof nm, "short%d", secs);
        t += minmove_run(k, r, nm);
    }
    return t;
}

static void gen_output_vectors(const std::string& od, std::string& digests, long& steps)
{
    mkdirs(od + "/output");
    auto emit = [&](const std::string& name, const std::string& text) {
        write_file(od + "/output/" + name + ".csv", text);
        long n = (long) std::count(text.begin(), text.end(), '\n');
        digests += name + " " + hash(text) + " " + istr(n) + "\n";
        steps += n;
    };
    char nm[80];
    for (int s = 0; s < 200; s++) { snprintf(nm, sizeof nm, "output-transform-%03d", s); emit(nm, transform_vector(s)); }
    for (int s = 0; s < 200; s++) { snprintf(nm, sizeof nm, "output-move-%03d", s); emit(nm, move_vector(s)); }
    emit("output-rounding", rounding_vector());
    for (int ax = 0; ax < 2; ax++)
        for (int mx = 0; mx < 8; mx++) { snprintf(nm, sizeof nm, "output-limit-%s-%d", ax ? "dec" : "ra", mx); emit(nm, limit_vector(ax, mx)); }
    for (int s = 0; s < 200; s++) { snprintf(nm, sizeof nm, "output-lockreflect-%03d", s); emit(nm, lock_vector(s)); }
    for (int s = 0; s < 120; s++) { snprintf(nm, sizeof nm, "misc-minmove-%03d", s); emit(nm, minmove_vector(s)); }
    emit("misc-minmove-edges", minmove_edges());
}
