/**
 * Closed-form critically damped scalar spring (zeta = 1).
 * Analytical stepping guarantees identical trajectories across 60 Hz and 120 Hz
 * displays without Euler integration drift, while velocity clamping prevents
 * overshoot on sudden stops or direction reversals.
 */
export class CriticalSpring
{
    private _value: number;
    private _target: number;
    private _velocity = 0;
    private _omega: number;
    private _precision: number;
    private _frame = 0;
    private _lastTime = 0;
    private _onUpdate: (value: number) => void;

    constructor(
        initial: number,
        onUpdate: (value: number) => void,
        omega = 24,
        precision = 0.004
    )
    {
        this._value = initial;
        this._target = initial;
        this._omega = omega;
        this._precision = precision;
        this._onUpdate = onUpdate;
    }

    get value(): number
    {
        return this._value;
    }

    /**
     * Retarget the spring while preserving monotonic forward momentum.
     * @param next Destination value
     * @param instant Settle immediately without scheduling animation frames
     */
    set(next: number, instant = false): void
    {
        this._target = next;
        if (instant || Math.abs(next - this._value) < this._precision)
        {
            this._settle();
            return;
        }
        const error = next - this._value;
        // Clamp velocity toward the new target so fast scroll stops never overshoot.
        if (error * this._velocity < 0)
        {
            this._velocity = 0;
        }
        else
        {
            const limit = this._omega * Math.abs(error);
            if (Math.abs(this._velocity) > limit)
            {
                this._velocity = Math.sign(this._velocity) * limit;
            }
        }
        if (!this._frame)
        {
            this._lastTime = performance.now();
            this._frame = requestAnimationFrame(this._tick);
        }
    }

    /**
     * Settle immediately to the current target and release any scheduled frame.
     */
    snap(): void
    {
        this._settle();
    }

    /**
     * Cancel any pending frame when the owning component unmounts.
     */
    destroy(): void
    {
        if (this._frame)
        {
            cancelAnimationFrame(this._frame);
            this._frame = 0;
        }
        this._velocity = 0;
    }

    private _tick = (now: number): void =>
    {
        this._frame = 0;
        // Clamp large frame gaps (e.g. tab wake) to 1/30s to keep motion bounded.
        const dt = Math.min(Math.max((now - this._lastTime) / 1000, 0), 1 / 30);
        this._lastTime = now;
        const error = this._value - this._target;
        const decay = Math.exp(-this._omega * dt);
        const linear = this._velocity + (this._omega * error);
        const nextValue = this._target + ((error + (linear * dt)) * decay);
        const nextVelocity = (this._velocity - (this._omega * linear * dt)) * decay;
        if (
            Math.abs(nextValue - this._target) < this._precision
            && Math.abs(nextVelocity) < this._precision * this._omega
        )
        {
            this._settle();
            return;
        }
        this._value = nextValue;
        this._velocity = nextVelocity;
        this._onUpdate(nextValue);
        this._frame = requestAnimationFrame(this._tick);
    };

    private _settle(): void
    {
        if (this._frame)
        {
            cancelAnimationFrame(this._frame);
            this._frame = 0;
        }
        this._velocity = 0;
        if (this._value !== this._target)
        {
            this._value = this._target;
            this._onUpdate(this._value);
        }
    }
}
