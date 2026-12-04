export class TestSearchChannel<T = unknown>
{
    static readonly instances: TestSearchChannel[] = [];

    onmessage: (update: T) => void;

    constructor(listener: (update: T) => void)
    {
        this.onmessage = listener;
        TestSearchChannel.instances.push(this as TestSearchChannel);
    }
}
