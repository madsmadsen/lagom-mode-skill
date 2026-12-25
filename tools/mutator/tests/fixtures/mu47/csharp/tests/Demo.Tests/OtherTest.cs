using NUnit.Framework;

namespace Demo
{
    [TestFixture]
    public class OtherTest
    {
        [Test]
        public void Eq()
        {
            Assert.IsTrue(Foo.Eq(1, 1));
            Assert.IsFalse(Foo.Eq(1, 2));
        }
    }
}
